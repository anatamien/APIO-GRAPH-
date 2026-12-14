use super::{Cell, Fit, Grid, Options, Phase, Scan, dot, limits};
use anyhow::{Result, ensure};
use nalgebra::Vector3;
use serde::Serialize;

const MIN_WIDTH: f64 = 0.045;
const MAX_WIDTH: f64 = 7.0;

struct Line {
    phase: usize,
    hkl: Vector3<f64>,
}

#[derive(Clone)]
struct Parameters {
    // Each phase has its free cell coordinates followed by log H0 and angular broadening.
    phase: Vec<Vec<f64>>,
    zero: f64,
}

#[derive(Default)]
struct Kernel {
    start: usize,
    weighted: Vec<f64>,
    norm: f64,
    center: f64,
    width: f64,
}

struct Solution {
    parameters: Parameters,
    kernels: Vec<Kernel>,
    area: Vec<f64>,
    residual: Vec<f64>,
    sse: f64,
}

struct Problem<'a> {
    grid: &'a Grid,
    scan: &'a Scan,
    phases: &'a [Phase],
    ids: &'a [usize],
    lines: &'a [Line],
    asymmetric: bool,
}

#[derive(Serialize)]
pub struct PhaseEstimate {
    pub name: String,
    pub cell: Cell,
    pub apparent_size_a: f64,
    pub fwhm_at_2theta_deg: [f64; 3],
    pub active_lines: usize,
    pub reached_bound: bool,
}

#[derive(Serialize)]
pub struct ReflectionEstimate {
    pub phase: usize,
    pub hkl: [i32; 3],
    pub two_theta_deg: f64,
    pub fwhm_deg: f64,
    pub scherrer_apparent_a: f64,
    pub integrated_intensity: f64,
}

#[derive(Serialize)]
pub struct Decomposition {
    pub rwp_pct: f64,
    pub cif_rwp_pct: f64,
    pub zero_shift_deg: f64,
    pub fwhm_reference_angles_deg: [f64; 3],
    pub phases: Vec<PhaseEstimate>,
    pub reflections: Vec<ReflectionEstimate>,
    pub starts: usize,
    pub asymmetric: bool,
    #[serde(skip)]
    pub profile: Vec<f64>,
    #[serde(skip)]
    pub background: Vec<f64>,
}

fn grouped_lines(phases: &[Phase], ids: &[usize]) -> Vec<Line> {
    let mut all = Vec::new();
    for (slot, &index) in ids.iter().enumerate() {
        let phase = &phases[index];
        let base = phase.base.reciprocal().unwrap();
        let probes: Vec<_> = (0..phase.cell_groups.len())
            .map(|i| {
                let mut p = vec![0.0; phase.cell_groups.len()];
                p[i] = if phase.cell_groups[i][0] < 3 {
                    0.017
                } else {
                    1.3
                };
                phase.cell(&p).reciprocal().unwrap_or(base)
            })
            .collect();
        let mut entries: Vec<_> = phase
            .lines
            .iter()
            .map(|line| {
                let h = line.hkl;
                let signature: Vec<_> = std::iter::once(&base)
                    .chain(&probes)
                    .map(|m| (h.dot(&(m * h)) * 1e8).round() as i64)
                    .collect();
                (signature, line.intensity, h)
            })
            .collect();
        entries.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| b.1.total_cmp(&a.1)));
        entries.dedup_by(|b, a| a.0 == b.0);
        all.extend(
            entries
                .into_iter()
                .map(|(_, _, hkl)| Line { phase: slot, hkl }),
        );
    }
    all
}

fn width(profile: &[f64], theta: f64) -> f64 {
    let base = profile[0].exp() / theta.cos();
    base.hypot(profile[1] * theta.tan())
}

pub(crate) fn apparent_scherrer(wavelength: f64, two_theta_deg: f64, fwhm_deg: f64) -> f64 {
    crate::scherrer::scherrer_length(0.9, wavelength, two_theta_deg, fwhm_deg)
}

struct PeakShape {
    low: f64,
    high: f64,
    eta_low: f64,
    eta_high: f64,
    area_at_unit_height: f64,
}

impl PeakShape {
    fn new(fwhm: f64, asymmetry: &[f64]) -> Self {
        let (ratio, eta_low, eta_high) = match asymmetry {
            [log_ratio, left, right] => (log_ratio.exp(), *left, *right),
            _ => (1.0, 0.45, 0.45),
        };
        let low = 2.0 * fwhm * ratio / (1.0 + ratio);
        let high = 2.0 * fwhm / (1.0 + ratio);
        let integral =
            |w, eta| w / 2.0 * (eta * std::f64::consts::FRAC_PI_2 + (1.0 - eta) / 0.9394372787);
        Self {
            low,
            high,
            eta_low,
            eta_high,
            area_at_unit_height: integral(low, eta_low) + integral(high, eta_high),
        }
    }

    fn density(&self, offset: f64) -> f64 {
        let (w, eta) = if offset < 0.0 {
            (self.low, self.eta_low)
        } else {
            (self.high, self.eta_high)
        };
        let z = 4.0 * (offset / w).powi(2);
        ((1.0 - eta) * (-std::f64::consts::LN_2 * z).exp() + eta / (1.0 + z))
            / self.area_at_unit_height
    }
}

impl Problem<'_> {
    fn kernels<'b>(
        &'b self,
        parameters: &'b Parameters,
        weighted: bool,
    ) -> impl Iterator<Item = Kernel> + 'b {
        let g = self.grid;
        let cells: Vec<_> = self
            .ids
            .iter()
            .zip(&parameters.phase)
            .map(|(&i, p)| self.phases[i].cell(p).reciprocal().unwrap())
            .collect();
        let first = g.x[0];
        let last = *g.x.last().unwrap();
        self.lines.iter().map(move |line| {
            let theta_factor = (line.hkl.dot(&(cells[line.phase] * line.hkl))).sqrt() / 2.0;
            let cell_terms = self.phases[self.ids[line.phase]].cell_groups.len();
            let profile = &parameters.phase[line.phase][cell_terms..];
            let mut peaks = Vec::with_capacity(2);
            let mut low = last;
            let mut high = first;
            for (&wave, &fraction) in self
                .scan
                .radiation
                .wavelengths_a
                .iter()
                .zip(&self.scan.radiation.relative_intensity)
            {
                let s = wave * theta_factor;
                if !(0.0..1.0).contains(&s) {
                    return Kernel::default();
                }
                let theta = s.asin();
                let center = 2.0 * theta.to_degrees() + parameters.zero;
                let w = width(profile, theta);
                let shape = PeakShape::new(w, &profile[2..]);
                low = low.min(center - (6.0 * shape.low).min(12.0));
                high = high.max(center + (6.0 * shape.high).min(12.0));
                peaks.push((center, w, fraction));
            }
            let (center, w, _) = peaks[0];
            if center < first || center > last {
                return Kernel::default();
            }
            let start = g.x.partition_point(|&x| x < low);
            let stop = g.x.partition_point(|&x| x <= high);
            let mut values = vec![0.0; stop - start];
            for (c, w, fraction) in peaks {
                if self.asymmetric {
                    let shape = PeakShape::new(w, &profile[2..]);
                    for (k, v) in values.iter_mut().enumerate() {
                        *v += fraction * shape.density(g.x[start + k] - c);
                    }
                    continue;
                }
                let gauss = fraction * 0.55 * 0.9394372787 / w;
                let lorentz = fraction * 0.45 * std::f64::consts::FRAC_2_PI / w;
                for (k, v) in values.iter_mut().enumerate() {
                    let z = ((g.x[start + k] - c) / w).powi(2);
                    *v += gauss * (-4.0 * std::f64::consts::LN_2 * z).exp()
                        + lorentz / (1.0 + 4.0 * z);
                }
            }
            if weighted {
                for (v, w) in values.iter_mut().zip(&g.sw[start..stop]) {
                    *v *= w;
                }
            }
            Kernel {
                start,
                norm: dot(&values, &values),
                weighted: values,
                center,
                width: w,
            }
        })
    }
    fn solve(&self, parameters: Parameters, initial: &[f64], sweeps: usize) -> Solution {
        let g = self.grid;
        let kernels: Vec<_> = self.kernels(&parameters, true).collect();
        let mut area = initial.to_vec();
        area.resize(self.lines.len(), 0.0);
        let mut residual: Vec<_> =
            g.y.iter()
                .zip(&g.base)
                .zip(&g.sw)
                .map(|((y, b), w)| (y - b) * w)
                .collect();
        for (k, a) in kernels.iter().zip(&mut area) {
            if k.norm <= 1e-22 {
                *a = 0.0;
            }
            apply(k, &mut residual, -*a);
        }
        let mut solution = Solution {
            parameters,
            kernels,
            area,
            residual,
            sse: 0.0,
        };
        solution.relax(g, sweeps);
        solution
    }
}

fn apply(k: &Kernel, residual: &mut [f64], delta: f64) {
    for (r, &v) in residual[k.start..k.start + k.weighted.len()]
        .iter_mut()
        .zip(&k.weighted)
    {
        *r += delta * v;
    }
}

impl Solution {
    fn relax(&mut self, grid: &Grid, sweeps: usize) {
        self.residual = grid.project(&self.residual);
        let mut previous = dot(&self.residual, &self.residual);
        for pass in 0..sweeps {
            let len = self.area.len();
            for offset in 0..len {
                let i = if pass % 2 == 0 {
                    offset
                } else {
                    len - 1 - offset
                };
                let k = &self.kernels[i];
                if k.norm <= 1e-22 {
                    continue;
                }
                let edge = k.start + k.weighted.len();
                let correction = dot(&self.residual[k.start..edge], &k.weighted) / k.norm;
                let updated = (self.area[i] + correction).max(0.0);
                let delta = updated - self.area[i];
                if delta != 0.0 {
                    apply(k, &mut self.residual, -delta);
                    self.area[i] = updated;
                }
            }
            self.residual = grid.project(&self.residual);
            let sse = dot(&self.residual, &self.residual);
            if previous - sse <= 1e-9 * grid.yy.max(1e-12) {
                break;
            }
            previous = sse;
        }
        self.sse = dot(&self.residual, &self.residual);
    }
}

fn bounds(phase: &Phase, k: usize, opt: Options) -> (f64, f64, f64) {
    let n = phase.cell_groups.len();
    if k < n {
        limits(phase, k, opt)
    } else if k == n {
        (MIN_WIDTH.ln(), MAX_WIDTH.ln(), 0.45)
    } else {
        match k - n {
            1 => (0.0, 4.0, 0.4),
            2 => (-1.4, 1.4, 0.35),
            _ => (0.0, 1.0, 0.20),
        }
    }
}

fn refine(
    problem: &Problem<'_>,
    mut fit: Solution,
    opt: Options,
    schedule: &[f64],
    sweeps: usize,
) -> Solution {
    for &step in schedule {
        for _ in 0..24 {
            let before = fit.sse;
            fit.relax(problem.grid, sweeps);
            for (slot, &id) in problem.ids.iter().enumerate() {
                for k in (0..fit.parameters.phase[slot].len()).rev() {
                    let (lo, hi, step0) = bounds(&problem.phases[id], k, opt);
                    let x = fit.parameters.phase[slot][k];
                    for value in [(x - step0 * step).max(lo), (x + step0 * step).min(hi)] {
                        if value == x {
                            continue;
                        }
                        let mut p = fit.parameters.clone();
                        p.phase[slot][k] = value;
                        if problem.phases[id]
                            .cell(&p.phase[slot])
                            .reciprocal()
                            .is_none()
                        {
                            continue;
                        }
                        let candidate = problem.solve(p, &fit.area, sweeps);
                        if candidate.sse < fit.sse {
                            fit = candidate;
                        }
                    }
                }
            }
            if opt.zero_range > 0.0 {
                let x = fit.parameters.zero;
                for shift in [
                    (x - 0.045 * step).max(-opt.zero_range),
                    (x + 0.045 * step).min(opt.zero_range),
                ] {
                    if shift == x {
                        continue;
                    }
                    let mut p = fit.parameters.clone();
                    p.zero = shift;
                    let candidate = problem.solve(p, &fit.area, sweeps);
                    if candidate.sse < fit.sse {
                        fit = candidate;
                    }
                }
            }
            if before - fit.sse <= 1e-9 * problem.grid.yy.max(1e-12) {
                break;
            }
        }
    }
    fit.relax(problem.grid, 4 * sweeps);
    fit
}

pub fn run(
    scan: &Scan,
    phases: &[Phase],
    opt: Options,
    structural: &Fit,
    asymmetric: bool,
) -> Result<Decomposition> {
    let components = &structural.model.parts;
    let ids: Vec<_> = components.iter().map(|p| p.phase).collect();
    let lines = grouped_lines(phases, &ids);
    ensure!(
        !lines.is_empty(),
        "no CIF reflection positions for decomposition"
    );
    let full = Grid::new(scan, opt, 1)?;
    let dx = (full.x[full.x.len() - 1] - full.x[0]) / (full.x.len() - 1) as f64;
    let stride = (0.038 / dx).round().max(1.0) as usize;
    let coarse = Grid::new(scan, opt, stride)?;
    let problem = |grid| Problem {
        grid,
        scan,
        phases,
        ids: &ids,
        lines: &lines,
        asymmetric,
    };
    let reduced = problem(&coarse);
    let complete = problem(&full);
    let add_shape = |p: &mut Vec<f64>| {
        if asymmetric {
            p.extend([0.0, 0.45, 0.45]);
        }
    };
    let from_fit = Parameters {
        phase: components
            .iter()
            .map(|c| {
                let mut p = c.p.clone();
                p.push(0.0);
                add_shape(&mut p);
                p
            })
            .collect(),
        zero: structural.model.zero,
    };
    let nominal = |w: f64| Parameters {
        phase: ids
            .iter()
            .map(|&i| {
                let mut p = vec![0.0; phases[i].cell_groups.len()];
                p.extend([w.ln(), 0.0]);
                add_shape(&mut p);
                p
            })
            .collect(),
        zero: 0.0,
    };
    let starts = [from_fit, nominal(0.20), nominal(0.85)];
    let nstarts = starts.len();
    let mut candidates: Vec<_> = starts
        .into_iter()
        .map(|p| {
            let fit = reduced.solve(p, &[], 24);
            refine(&reduced, fit, opt, &[1.0, 0.48, 0.22, 0.10], 5)
        })
        .collect();
    candidates.sort_by(|a, b| a.sse.total_cmp(&b.sse));
    let mut best = candidates
        .into_iter()
        .take(2)
        .map(|s| {
            let fit = complete.solve(s.parameters, &s.area, 28);
            refine(&complete, fit, opt, &[0.45, 0.2, 0.09, 0.04], 6)
        })
        .min_by(|a, b| a.sse.total_cmp(&b.sse))
        .unwrap();
    best.relax(&full, 100);
    let references = [10.0_f64, 30.0, 60.0];
    let mut signal = vec![0.0; full.x.len()];
    let mut reflections = Vec::new();
    let mut active = vec![0; ids.len()];
    let wavelength = scan.radiation.wavelengths_a[0];
    for ((k, &a), l) in best.kernels.iter().zip(&best.area).zip(&lines) {
        if a > 0.0 {
            apply(k, &mut signal, a);
            active[l.phase] += 1;
            reflections.push(ReflectionEstimate {
                phase: l.phase,
                hkl: [l.hkl.x as i32, l.hkl.y as i32, l.hkl.z as i32],
                two_theta_deg: k.center,
                fwhm_deg: k.width,
                scherrer_apparent_a: apparent_scherrer(
                    wavelength,
                    k.center - best.parameters.zero,
                    k.width,
                ),
                integrated_intensity: a,
            });
        }
    }
    ensure!(
        !reflections.is_empty(),
        "all fitted reflection areas are zero"
    );
    let estimates = ids
        .iter()
        .enumerate()
        .map(|(i, &id)| {
            let phase = &phases[id];
            let p = &best.parameters.phase[i];
            let profile = &p[phase.cell_groups.len()..];
            PhaseEstimate {
                name: phase.name.clone(),
                cell: phase.cell(p),
                apparent_size_a: apparent_scherrer(wavelength, 0.0, profile[0].exp()),
                fwhm_at_2theta_deg: references.map(|a| width(profile, a.to_radians() / 2.0)),
                active_lines: active[i],
                reached_bound: p.iter().enumerate().any(|(j, &v)| {
                    let (lo, hi, _) = bounds(phase, j, opt);
                    lo < hi
                        && ((v - lo).abs() < 0.001 && j != phase.cell_groups.len() + 1
                            || (hi - v).abs() < 0.001)
                }),
            }
        })
        .collect();
    let (profile, background) = if full.sw.contains(&0.) {
        let weighted_residual: Vec<_> = full
            .y
            .iter()
            .zip(&full.base)
            .zip(&full.sw)
            .zip(&signal)
            .map(|(((y, b), w), s)| (y - b) * w - s)
            .collect();
        let background = full
            .background_from_residual(&weighted_residual)
            .expect("zero weights retain an unweighted basis");
        let mut unweighted_signal = vec![0.; full.x.len()];
        // Stream one kernel at a time: no second collection of all peak arrays.
        for (kernel, &area) in complete.kernels(&best.parameters, false).zip(&best.area) {
            if area > 0. {
                apply(&kernel, &mut unweighted_signal, area);
            }
        }
        let profile = background
            .iter()
            .zip(unweighted_signal)
            .map(|(b, s)| b + s)
            .collect::<Vec<_>>();
        (profile, background)
    } else {
        let profile: Vec<_> = full
            .y
            .iter()
            .zip(&best.residual)
            .zip(&full.sw)
            .map(|((&y, &r), &w)| y - r / w)
            .collect();
        let background = profile
            .iter()
            .zip(signal)
            .zip(&full.sw)
            .map(|((&y, s), w)| y - s / w)
            .collect::<Vec<f64>>();
        (profile, background)
    };
    ensure!(
        !opt.anchored_background || background.iter().all(|b| b.is_finite() && *b >= -1e-9),
        "WPD produced a negative anchored background; it is not an accepted decomposition"
    );
    Ok(Decomposition {
        rwp_pct: full.data_rwp(&profile),
        cif_rwp_pct: structural.rwp,
        zero_shift_deg: best.parameters.zero,
        fwhm_reference_angles_deg: references,
        phases: estimates,
        reflections,
        starts: nstarts,
        asymmetric,
        profile,
        background,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{crystal::Reflection, scan::Radiation};

    #[test]
    fn refinement_repeats_coordinate_steps_until_the_peak_shift_converges() {
        let opt = Options {
            anchored_background: false,
            background_flex: 1.0,
            max_phases: 1,
            beam: 4,
            min_angle: 12.0,
            max_angle: 65.0,
            background: 15.0,
            cell_range: 0.0,
            zero_range: 0.15,
            layered: false,
            profile_model: None,
            fcj_geometry: None,
            instrument: None,
        };
        let phases = [Phase {
            name: "synthetic cubic".into(),
            path: "test.cif".into(),
            space_group: "test".into(),
            elements: vec![],
            base: Cell {
                a: 4.0,
                b: 4.0,
                c: 4.0,
                alpha: 90.0,
                beta: 90.0,
                gamma: 90.0,
            },
            mass_u: 100.0,
            lines: [[1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [1.0, 1.0, 1.0]]
                .iter()
                .map(|v| Reflection {
                    hkl: Vector3::from_row_slice(v),
                    intensity: 1.0,
                })
                .collect(),
            cell_groups: vec![vec![0, 1, 2]],
            diagnostics: vec![],
        }];
        let ids = [0];
        let lines = grouped_lines(&phases, &ids);
        let x: Vec<_> = (0..1300).map(|i| 12.0 + 0.04 * i as f64).collect();
        let mut scan = Scan {
            bank: None,
            y: x.iter().map(|&v| 100.0 + 0.3 * v).collect(),
            weights: vec![1.0; x.len()],
            x,
            radiation: Radiation {
                wavelengths_a: vec![1.5406],
                relative_intensity: vec![1.0],
                source: "synthetic".into(),
            },
            meta: Default::default(),
            fixed_background: None,
            background_anchors: None,
        };
        let target = Parameters {
            phase: vec![vec![0.0, 0.22_f64.ln(), 0.0]],
            zero: 0.12,
        };
        let grid = Grid::new(&scan, opt, 1).unwrap();
        let generated = Problem {
            grid: &grid,
            scan: &scan,
            phases: &phases,
            ids: &ids,
            lines: &lines,
            asymmetric: false,
        }
        .solve(target.clone(), &[], 1);
        for (kernel, area) in generated.kernels.iter().zip([500.0, 700.0, 300.0]) {
            apply(kernel, &mut scan.y, area);
        }
        let grid = Grid::new(&scan, opt, 1).unwrap();
        let problem = Problem {
            grid: &grid,
            scan: &scan,
            phases: &phases,
            ids: &ids,
            lines: &lines,
            asymmetric: false,
        };
        let initial = problem.solve(
            Parameters {
                zero: 0.0,
                ..target
            },
            &[],
            100,
        );
        let fitted = refine(
            &problem,
            initial,
            opt,
            &[1.0, 0.48, 0.22, 0.10, 0.04, 0.01],
            16,
        );
        assert!(
            (fitted.parameters.zero - 0.12).abs() < 0.001,
            "a noise-free shift remains unconverged: {}",
            fitted.parameters.zero
        );
        assert!(
            grid.rwp(fitted.sse) < 0.2,
            "noise-free Rwp: {}",
            grid.rwp(fitted.sse)
        );
    }

    #[test]
    fn independent_areas_are_recovered_and_equivalent_peaks_are_grouped() {
        independent_areas_fixture(false);
        independent_areas_fixture(true);
    }

    fn independent_areas_fixture(anchored: bool) {
        let opt = Options {
            anchored_background: anchored,
            background_flex: 1.0,
            max_phases: 1,
            beam: 4,
            min_angle: 12.0,
            max_angle: 65.0,
            background: 9.0,
            cell_range: 0.12,
            zero_range: 0.15,
            layered: false,
            profile_model: None,
            fcj_geometry: None,
            instrument: None,
        };
        let hkl = [
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [1.0, 1.0, 0.0],
            [1.0, 1.0, 1.0],
        ];
        let phases = [Phase {
            name: "cubic".into(),
            path: "test.cif".into(),
            space_group: "test".into(),
            elements: vec![],
            base: Cell {
                a: 4.0,
                b: 4.0,
                c: 4.0,
                alpha: 90.0,
                beta: 90.0,
                gamma: 90.0,
            },
            mass_u: 100.0,
            lines: hkl
                .iter()
                .map(|v| Reflection {
                    hkl: Vector3::from_row_slice(v),
                    intensity: 1.0,
                })
                .collect(),
            cell_groups: vec![vec![0, 1, 2]],
            diagnostics: vec![],
        }];
        let ids = [0];
        let lines = grouped_lines(&phases, &ids);
        assert_eq!(lines.len(), 3);
        let x: Vec<_> = (0..1000).map(|i| 12.0 + 0.05 * i as f64).collect();
        let mut scan = Scan {
            bank: None,
            y: x.iter().map(|x| 90.0 + 0.3 * x).collect(),
            weights: vec![1.0; x.len()],
            x,
            radiation: Radiation {
                wavelengths_a: vec![1.5406, 1.54439],
                relative_intensity: vec![2.0 / 3.0, 1.0 / 3.0],
                source: "test".into(),
            },
            meta: Default::default(),
            fixed_background: None,
            background_anchors: anchored.then(|| crate::background::AnchorSet {
                anchors: [12.0, 25.0, 40.0, 55.0, 65.0]
                    .iter()
                    .map(|&x| crate::background::Anchor::new(x, 90.0 + 0.3 * x, 0.1))
                    .collect(),
                reviewed: true,
                source: "independent synthetic baseline".into(),
                independent_of_profile: true,
            }),
        };
        let p = Parameters {
            phase: vec![vec![0.0, 0.22_f64.ln(), 0.2]],
            zero: 0.05,
        };
        let grid = Grid::new(&scan, opt, 1).unwrap();
        let generated = Problem {
            grid: &grid,
            scan: &scan,
            phases: &phases,
            ids: &ids,
            lines: &lines,
            asymmetric: false,
        }
        .solve(p.clone(), &[], 1);
        for (kernel, area) in generated.kernels.iter().zip([13.0, 50.0, 9.0]) {
            apply(kernel, &mut scan.y, area);
        }
        let grid = Grid::new(&scan, opt, 1).unwrap();
        let fitted = Problem {
            grid: &grid,
            scan: &scan,
            phases: &phases,
            ids: &ids,
            lines: &lines,
            asymmetric: false,
        }
        .solve(p, &[], 200);
        for (a, b) in fitted.area.iter().zip([13.0, 50.0, 9.0]) {
            assert!((a - b).abs() < 0.01);
        }
        assert!(grid.rwp(fitted.sse) < 1e-4);
    }

    #[test]
    fn split_peak_preserves_width_and_normalization() {
        let fwhm = 0.6;
        let peak = PeakShape::new(fwhm, &[2.0_f64.ln(), 0.2, 0.8]);
        assert!((peak.low / peak.high - 2.0).abs() < 1e-12);
        assert!((0.5 * (peak.low + peak.high) - fwhm).abs() < 1e-12);
        for x in [-peak.low / 2.0, peak.high / 2.0] {
            assert!((peak.density(x) / peak.density(0.0) - 0.5).abs() < 1e-12);
        }
        let dx = 0.01;
        let area: f64 = (-20_000..=20_000)
            .map(|i| dx * peak.density(dx * f64::from(i)))
            .sum();
        assert!((area - 1.0).abs() < 0.001);
    }
}

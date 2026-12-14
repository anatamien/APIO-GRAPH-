use crate::{
    crystal::{Cell, Phase},
    scan::Scan,
};
use anyhow::{Context, Result, ensure};
use nalgebra::{DMatrix, DVector};
use serde::Serialize;
pub mod refinement;
#[path = "validation.rs"]
pub mod validation;
#[path = "wpd.rs"]
pub mod wpd;

const COARSE_STEPS: &[f64] = &[1.4, 1.0, 0.65, 0.38];
const FULL_STEPS: &[f64] = &[0.8, 0.45, 0.25, 0.12, 0.06];
const CLOSE_SCORE: f64 = 6.0;
const NOTICEABLE_WEIGHT_SHIFT_PP: f64 = 3.0;

#[derive(Clone, Copy, Serialize)]
pub struct Options {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fcj_geometry: Option<crate::fcj::Geometry>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub profile_model: Option<crate::profile::ProfileModel>,
    pub max_phases: usize,
    pub beam: usize,
    pub min_angle: f64,
    pub max_angle: f64,
    pub background: f64,
    pub anchored_background: bool,
    pub background_flex: f64,
    pub cell_range: f64,
    pub zero_range: f64,
    pub layered: bool,
    pub instrument: Option<[f64; 3]>,
}

#[derive(Clone)]
pub struct Component {
    pub phase: usize,
    pub p: Vec<f64>,
}
#[derive(Clone)]
pub struct Model {
    pub asymmetry: f64,
    pub parts: Vec<Component>,
    pub zero: f64,
    pub scales: Vec<f64>,
    pub score: f64,
    pub sse: f64,
}
struct Grid {
    x: Vec<f64>,
    y: Vec<f64>,
    sw: Vec<f64>,
    q: Vec<Vec<f64>>,
    unweighted_basis: Option<Vec<Vec<f64>>>,
    yy: f64,
    yp: Vec<f64>,
    denominator: f64,
    base: Vec<f64>,
    anchors: Option<crate::background::AnchorSet>,
    observations: usize,
    evidence: f64,
}
struct Template {
    projection: Vec<f64>,
    norm: f64,
    cross: f64,
}
struct Variant {
    part: Component,
    t: Template,
}
struct SearchModel {
    variants: Vec<(usize, usize)>,
    scales: Vec<f64>,
    score: f64,
}
#[derive(Serialize)]
pub struct PhaseResult {
    pub name: String,
    pub cif: String,
    pub space_group: String,
    pub cell: Cell,
    pub cell_sigma: [Option<f64>; 6],
    pub volume_a3: f64,
    pub size_a: Option<f64>,
    pub size_sigma_a: Option<f64>,
    pub size_001_a: Option<f64>,
    pub size_001_sigma_a: Option<f64>,
    pub weight_pct: f64,
    pub active: bool,
    pub weight_sigma_pp: Option<f64>,
    pub weight_background_shift_pp: f64,
    pub weight_nearby_fit_range_pct: [f64; 2],
    pub cif_diagnostics: Vec<String>,
}
#[derive(Serialize)]
pub struct Alternative {
    pub phases: Vec<String>,
    pub screening_rwp_pct: f64,
    pub score: f64,
}
#[derive(Serialize)]
pub struct RefinedAlternative {
    pub phases: Vec<String>,
    pub weights_pct: Vec<f64>,
    pub rwp_pct: f64,
    pub delta_score: f64,
    pub zero_shift_deg: f64,
    pub selection_score: f64,
    pub penalized_objective_sse: f64,
}
#[derive(Serialize)]
pub struct ReflectionCheck {
    pub phase: String,
    pub comparison_phases: Vec<String>,
    pub windows: Vec<ReflectionWindow>,
}

#[derive(Serialize)]
pub struct ReflectionWindow {
    pub center_deg: f64,
    pub range_deg: [f64; 2],
    pub hkl: [i32; 3],
    pub nearest_other_peak_deg: Option<f64>,
    pub other_nominal_relative_height: f64,
    pub points: usize,
    pub training_weight_pct: f64,
    pub rwp_without_pct: f64,
    pub rwp_with_pct: f64,
    pub sse_improvement_pct: f64,
    pub peak_shape_ratio: Option<f64>,
    #[serde(skip)]
    pub curves: Vec<[f64; 4]>,
}
pub struct Fit {
    pub refinement: Option<crate::refinement::RefinementReport>,
    pub x: Vec<f64>,
    pub y: Vec<f64>,
    pub weights: Vec<f64>,
    pub fit: Vec<f64>,
    pub background: Vec<f64>,
    pub best_single: Option<Vec<f64>>,
    pub contributions: Vec<Vec<f64>>,
    pub phases: Vec<PhaseResult>,
    pub alternatives: Vec<Alternative>,
    pub refined_alternatives: Vec<RefinedAlternative>,
    pub background_check_rwp: f64,
    pub background_check_weights_pct: Vec<f64>,
    pub starts_tried: usize,
    pub composition_sensitive: bool,
    pub rwp: f64,
    pub zero: f64,
    pub notes: Vec<String>,
    pub background_initial: Vec<f64>,
    pub background_diagnostics: Option<crate::background::Diagnostics>,
    pub selection_score: f64,
    pub penalized_objective_sse: f64,
    model: Model,
}
impl Fit {
    pub fn phase_indices(&self) -> Vec<usize> {
        self.model.parts.iter().map(|p| p.phase).collect()
    }
}

fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(a, b)| a * b).sum()
}

fn cubic_basis(x: f64, knots: &[f64]) -> Vec<f64> {
    let last = knots.len() - 1;
    if x >= knots[last] {
        let mut vals = vec![0.0; last - 3];
        *vals.last_mut().unwrap() = 1.0;
        return vals;
    }
    let mut b: Vec<f64> = knots
        .windows(2)
        .map(|p| if p[0] <= x && x < p[1] { 1.0 } else { 0.0 })
        .collect();
    for degree in 1..=3 {
        for j in 0..last - degree {
            let left = knots[j + degree] - knots[j];
            let right = knots[j + degree + 1] - knots[j + 1];
            b[j] = (if left > 0.0 {
                (x - knots[j]) / left * b[j]
            } else {
                0.0
            }) + (if right > 0.0 {
                (knots[j + degree + 1] - x) / right * b[j + 1]
            } else {
                0.0
            });
        }
    }
    b.truncate(last - 3);
    b
}

fn read_fixed_background(path: &str, x: &[f64]) -> Result<Vec<f64>> {
    let text = std::fs::read_to_string(path).context("cannot read fixed-background TSV")?;
    let mut lines = text.lines();
    let header: Vec<_> = lines
        .next()
        .context("empty fixed-background TSV")?
        .trim_start_matches('\u{feff}')
        .split_whitespace()
        .collect();
    let bx = header
        .iter()
        .position(|h| *h == "two_theta_deg")
        .context("fixed curve requires two_theta_deg")?;
    let by = header
        .iter()
        .position(|h| *h == "wpd_background")
        .or_else(|| header.iter().position(|h| *h == "background"))
        .context("fixed curve requires background or wpd_background")?;
    let mut points: Vec<(f64, f64)> = Vec::new();
    for line in lines.filter(|l| !l.trim().is_empty()) {
        let fields: Vec<_> = line.split_whitespace().collect();
        ensure!(fields.len() > bx.max(by), "truncated fixed-background TSV");
        let a: f64 = fields[bx].parse().context("bad fixed-background angle")?;
        let b: f64 = fields[by].parse().context("bad fixed-background level")?;
        ensure!(
            a.is_finite() && b.is_finite() && b >= 0.0,
            "invalid or negative fixed background"
        );
        ensure!(
            points.last().is_none_or(|p| a > p.0),
            "fixed-background angles must increase"
        );
        points.push((a, b));
    }
    ensure!(points.len() >= 40, "too few fixed-background points");
    x.iter()
        .map(|&a| {
            let j = points.partition_point(|p| p.0 < a - 1e-7);
            let p = points
                .get(j)
                .context("fixed background does not cover fit grid")?;
            ensure!(
                (p.0 - a).abs() < 1e-7,
                "fixed background must match measured points without interpolation"
            );
            Ok(p.1)
        })
        .collect()
}

impl Grid {
    fn new(scan: &Scan, opt: Options, stride: usize) -> Result<Self> {
        Self::with_holdout(scan, opt, stride, None)
    }

    fn with_holdout(
        scan: &Scan,
        opt: Options,
        stride: usize,
        holdout: Option<[f64; 2]>,
    ) -> Result<Self> {
        let excluded = scan.weights.contains(&0.);
        let selected: Vec<_> = scan
            .x
            .iter()
            .enumerate()
            .filter(|(_, x)| **x >= opt.min_angle && **x <= opt.max_angle)
            .map(|(i, _)| i)
            .step_by(stride)
            .collect();
        if excluded
            && stride > 1
            && selected
                .iter()
                .filter(|&&i| {
                    scan.weights[i] > 0.
                        && !holdout.is_some_and(|[lo, hi]| (lo..=hi).contains(&scan.x[i]))
                })
                .count()
                < 40
        {
            return Self::with_holdout(scan, opt, 1, holdout);
        }
        ensure!(
            selected.len() >= 40,
            "fewer than 40 points in the fit interval"
        );
        let x: Vec<_> = selected.iter().map(|&i| scan.x[i]).collect();
        let y: Vec<_> = selected.iter().map(|&i| scan.y[i]).collect();
        let sw: Vec<_> = selected
            .iter()
            .map(|&i| {
                if holdout.is_some_and(|[lo, hi]| (lo..=hi).contains(&scan.x[i])) {
                    0.0
                } else {
                    scan.weights[i].sqrt()
                }
            })
            .collect();
        ensure!(
            sw.iter().filter(|&&w| w > 0.0).count() >= 40,
            "fewer than 40 training points"
        );
        let source: Vec<usize> = scan
            .x
            .iter()
            .enumerate()
            .filter(|(_, x)| **x >= opt.min_angle && **x <= opt.max_angle)
            .map(|(i, _)| i)
            .collect();
        let lo = scan.x[source[0]];
        let hi = scan.x[*source.last().unwrap()];
        let mut base = vec![0.0; x.len()];
        let mut anchor_set = None;
        let mut penalties: Vec<Vec<f64>> = Vec::new();
        let mut knots = vec![lo; 4];
        let mut k = lo + opt.background;
        while k < hi - 0.3 * opt.background {
            knots.push(k);
            k += opt.background;
        }
        knots.extend([hi; 4]);
        if opt.anchored_background {
            let mut set = match &scan.background_anchors {
                Some(set) => set.clone(),
                None => {
                    let sx: Vec<_> = source.iter().map(|&i| scan.x[i]).collect();
                    let sy: Vec<_> = source.iter().map(|&i| scan.y[i]).collect();
                    let sw: Vec<_> = source.iter().map(|&i| scan.weights[i]).collect();
                    crate::background::AnchorSet {
                        anchors: crate::background::estimate_anchors(&sx, &sy, &sw, holdout)?,
                        reviewed: false,
                        independent_of_profile: false,
                        source: "automatic candidate support intervals; not manually reviewed"
                            .into(),
                    }
                }
            };
            if let Some([a, b]) = holdout {
                set.anchors.retain(|p| !(a..=b).contains(&p.two_theta_deg));
            }
            let plan = crate::background::Plan::new(lo, hi, &set.anchors, opt.background)?;
            knots = plan.knots.clone();
            base = x.iter().map(|&x| plan.value(x)).collect();
            if stride == 1 && opt.background_flex > 0.0 {
                // A tolerance-sized support shift carries a common 1% relative-profile
                // restraint budget, invariant to overall intensity/count scaling.
                let energy: f64 = y.iter().zip(&sw).map(|(y, w)| (y * w).powi(2)).sum();
                let restraint =
                    (energy * 1e-4 / set.anchors.len() as f64).sqrt() / opt.background_flex;
                for p in &set.anchors {
                    penalties.push(
                        crate::background::basis(p.two_theta_deg, &knots)
                            .iter()
                            .map(|v| v * restraint / p.tolerance)
                            .collect(),
                    );
                }
                penalties.extend(
                    plan.curvature_rows(opt.background)
                        .into_iter()
                        .map(|r| r.into_iter().map(|v| v * restraint).collect()),
                );
            }
            anchor_set = Some(set);
        }
        let mut q: Vec<Vec<f64>> = vec![Vec::with_capacity(x.len()); knots.len() - 4];
        for &x in &x {
            for (j, b) in cubic_basis(x, &knots).into_iter().enumerate() {
                q[j].push(b);
            }
        }
        // Weighted, orthonormal spline basis. Project it out before NNLS.
        let mut basis: Vec<Vec<f64>> = Vec::with_capacity(q.len());
        let mut unweighted_basis: Vec<Vec<f64>> = Vec::new();
        if opt.anchored_background && (stride != 1 || opt.background_flex == 0.0) {
            q.clear();
        }
        if let Some(path) = scan.meta.get("experimental_fixed_background_tsv") {
            ensure!(
                !opt.anchored_background && holdout.is_none(),
                "fixed curve is only a full-data conditional control"
            );
            base = read_fixed_background(path, &x)?;
            q.clear();
        }
        if let Some(values) = &scan.fixed_background {
            ensure!(
                !opt.anchored_background && holdout.is_none() && values.len() == scan.x.len(),
                "invalid in-memory fixed background"
            );
            base = selected.iter().map(|&i| values[i]).collect();
            ensure!(
                base.iter().all(|v| v.is_finite() && *v >= 0.),
                "invalid fixed background values"
            );
            q.clear();
        }
        for (j, mut values) in q.into_iter().enumerate() {
            let mut column: Vec<_> = values.iter().zip(&sw).map(|(b, w)| b * w).collect();
            column.extend(penalties.iter().map(|r| r[j]));
            for (i, previous) in basis.iter().enumerate() {
                let d = dot(&column, previous);
                for (v, p) in column.iter_mut().zip(previous) {
                    *v -= d * p;
                }
                if excluded || holdout.is_some() || opt.anchored_background {
                    for (v, p) in values.iter_mut().zip(&unweighted_basis[i]) {
                        *v -= d * p;
                    }
                }
            }
            let norm = dot(&column, &column).sqrt();
            if norm > 1e-9 {
                for v in &mut column {
                    *v /= norm;
                }
                basis.push(column);
                if excluded || holdout.is_some() || opt.anchored_background {
                    for v in &mut values {
                        *v /= norm;
                    }
                    unweighted_basis.push(values);
                }
            }
        }
        let yw: Vec<_> = y
            .iter()
            .zip(&base)
            .zip(&sw)
            .map(|((y, b), w)| (y - b) * w)
            .collect();
        let denominator = y.iter().zip(&sw).map(|(y, w)| (y * w).powi(2)).sum();
        let observations = if excluded {
            sw.iter().filter(|&&w| w > 0.).count()
        } else {
            x.len()
        };
        let evidence = if excluded {
            masked_evidence(&x, &sw)
        } else {
            ((x.last().unwrap() - x[0]) / 0.15)
                .min(x.len() as f64)
                .max(2.)
        };
        let mut g = Self {
            x,
            y,
            sw,
            q: basis,
            unweighted_basis: (excluded || holdout.is_some() || opt.anchored_background)
                .then_some(unweighted_basis),
            yy: 0.0,
            yp: Vec::new(),
            denominator,
            base,
            anchors: anchor_set,
            observations,
            evidence,
        };
        g.yp = g.project(&yw);
        g.yy = dot(&g.yp, &g.yp);
        Ok(g)
    }
    fn project(&self, weighted: &[f64]) -> Vec<f64> {
        let mut residual = weighted.to_vec();
        let dim = self.q.first().map_or(self.x.len(), Vec::len);
        residual.resize(dim, 0.0);
        for column in &self.q {
            let d = dot(weighted, column);
            for (a, b) in residual.iter_mut().zip(column) {
                *a -= d * b;
            }
        }
        residual
    }
    fn template(&self, values: Vec<f64>) -> Template {
        let weighted: Vec<_> = values.iter().zip(&self.sw).map(|(v, w)| v * w).collect();
        let projection = self.project(&weighted);
        let norm = dot(&projection, &projection);
        let cross = dot(&projection, &self.yp);
        Template {
            projection,
            norm,
            cross,
        }
    }
    fn score(&self, sse: f64, params: usize) -> f64 {
        // Adjacent oversampled points are not independent evidence of another phase.
        let n = self.evidence;
        n * (sse / self.observations as f64).max(1e-14).ln() + params as f64 * n.ln()
    }
    fn background_from_residual(&self, weighted: &[f64]) -> Option<Vec<f64>> {
        let basis = self.unweighted_basis.as_ref()?;
        let mut background = self.base.clone();
        for (q, values) in self.q.iter().zip(basis) {
            let coefficient = dot(weighted, q);
            for (b, v) in background.iter_mut().zip(values) {
                *b += coefficient * v;
            }
        }
        Some(background)
    }
    fn rwp(&self, sse: f64) -> f64 {
        100.0 * (sse / self.denominator).max(0.0).sqrt()
    }
    fn data_rwp(&self, calculated: &[f64]) -> f64 {
        self.rwp(
            self.y
                .iter()
                .zip(calculated)
                .zip(&self.sw)
                .map(|((y, c), w)| ((y - c) * w).powi(2))
                .sum(),
        )
    }
}

fn masked_evidence(x: &[f64], weights: &[f64]) -> f64 {
    let mut total = 0.;
    let mut start = 0.;
    let mut last = 0.;
    let mut count = 0;
    for (&x, &w) in x.iter().zip(weights).chain(std::iter::once((&0., &0.))) {
        if w > 0. {
            if count == 0 {
                start = x;
            }
            last = x;
            count += 1;
        } else if count > 0 {
            total += ((last - start) / 0.15).min(count as f64).max(1.);
            count = 0;
        }
    }
    total.max(2.)
}

fn projected_residual(grid: &Grid, t: &[&Template], s: &[f64]) -> Vec<f64> {
    let mut r = grid.yp.clone();
    for (t, s) in t.iter().zip(s) {
        for (y, x) in r.iter_mut().zip(&t.projection) {
            *y -= s * x;
        }
    }
    r
}

fn nnls(grid: &Grid, templates: &[&Template]) -> (Vec<f64>, f64) {
    let n = templates.len();
    let mut gram = DMatrix::<f64>::zeros(n, n);
    for i in 0..n {
        gram[(i, i)] = templates[i].norm;
        for j in 0..i {
            let g = dot(&templates[i].projection, &templates[j].projection);
            gram[(i, j)] = g;
            gram[(j, i)] = g;
        }
    }
    let mut best = vec![0.0; n];
    let mut best_sse = grid.yy;
    // Exact active-set search for the small phase count (at most six).
    for mask in 1..(1usize << n) {
        let indices: Vec<_> = (0..n).filter(|i| mask & (1 << i) != 0).collect();
        let g = DMatrix::from_fn(indices.len(), indices.len(), |i, j| {
            gram[(indices[i], indices[j])]
        });
        let b = DVector::from_iterator(indices.len(), indices.iter().map(|&i| templates[i].cross));
        let Some(chol) = g.cholesky() else { continue };
        let coefficients = chol.solve(&b);
        if coefficients.iter().any(|&s| !s.is_finite() || s < 0.0) {
            continue;
        }
        let sse = (grid.yy - b.dot(&coefficients)).max(0.0);
        if sse < best_sse {
            best_sse = sse;
            best.fill(0.0);
            for (i, &j) in indices.iter().enumerate() {
                best[j] = coefficients[i];
            }
        }
    }
    (best, best_sse)
}

fn shape(gauss: f64, lorentz: f64) -> (f64, f64) {
    let g = gauss;
    let l = lorentz;
    let width = (g.powi(5)
        + 2.69269 * g.powi(4) * l
        + 2.42843 * g.powi(3) * l * l
        + 4.47163 * g * g * l.powi(3)
        + 0.07842 * g * l.powi(4)
        + l.powi(5))
    .powf(0.2);
    let r = l / width;
    let eta = (1.36603 * r - 0.47719 * r * r + 0.11116 * r.powi(3)).clamp(0.0, 1.0);
    (width, eta)
}

struct Peak {
    bragg: f64,
    gaussian: f64,
    lorentzian: f64,
    center: f64,
    width: f64,
    eta: f64,
    area: f64,
    hkl: [i32; 3],
}

fn uses_layered_profile(phase: &Phase, options: Options) -> bool {
    // A cubic phase has no distinguished [001] direction in this powder model.
    options.layered && phase.cell_groups.as_slice() != [vec![0, 1, 2]]
}

fn visit_peaks(
    grid: &Grid,
    scan: &Scan,
    phase: &Phase,
    p: &[f64],
    zero: f64,
    opt: Options,
    mut visit: impl FnMut(Peak),
) {
    let cell = phase.cell(p);
    let Some(metric) = cell.reciprocal() else {
        return;
    };
    let j = phase.cell_groups.len();
    let base_width = p[j].exp();
    let normal_width = if uses_layered_profile(phase, opt) {
        p[j + 1].exp()
    } else {
        base_width
    };
    let texture = if uses_layered_profile(phase, opt) {
        p[j + 2].exp()
    } else {
        1.0
    };
    let c_star = metric.column(2);
    let min = grid.x[0];
    let max = *grid.x.last().unwrap();
    for line in &phase.lines {
        let hkl = &line.hkl;
        let q2 = hkl.dot(&(metric * hkl));
        if q2 <= 0.0 {
            continue;
        }
        let q = q2.sqrt();
        let cos2 = (hkl.dot(&c_star).powi(2) / (q2 * metric[(2, 2)])).clamp(0.0, 1.0);
        let particle_width =
            (base_width.powi(2) * (1.0 - cos2) + normal_width.powi(2) * cos2).sqrt();
        let orientation = (texture * texture * cos2 + (1.0 - cos2) / texture).powf(-1.5);
        for (&wave, &fraction) in scan
            .radiation
            .wavelengths_a
            .iter()
            .zip(&scan.radiation.relative_intensity)
        {
            let s = wave * q / 2.0;
            if !(0.006..0.999).contains(&s) {
                continue;
            }
            let theta = s.asin();
            let bragg = 2.0 * theta.to_degrees();
            let center = bragg + zero;
            if center < min - 10.0 || center > max + 10.0 {
                continue;
            }
            let c = (1.0 - s * s).sqrt();
            let tan = s / c;
            let gaussian = opt.instrument.map_or(0.0, |[u, v, w]| {
                if opt.profile_model.is_some() {
                    crate::profile::instrument_variance([u, v, w], theta.tan()).sqrt()
                } else {
                    (u * tan * tan + v * tan + w).max(0.0).sqrt()
                }
            });
            let lorentz = particle_width / c;
            // With no calibration use a mixed apparent peak instead of attributing all broadening to the sample.
            let (width, eta) = if opt.instrument.is_some() {
                shape(gaussian, lorentz)
            } else {
                (lorentz, 0.45)
            };
            let lp = (1.0 + (1.0 - 2.0 * s * s).powi(2)) / (s * s * c);
            // Division by mass² only conditions the fit. It is reversed in the mass-fraction conversion.
            let area = line.intensity / phase.mass_u.powi(2) * lp * fraction * orientation;
            visit(Peak {
                bragg,
                gaussian,
                lorentzian: lorentz,
                center,
                width,
                eta,
                area,
                hkl: [hkl.x as i32, hkl.y as i32, hkl.z as i32],
            });
        }
    }
}

fn profile(
    grid: &Grid,
    scan: &Scan,
    phase: &Phase,
    p: &[f64],
    zero: f64,
    opt: Options,
    asymmetry: f64,
) -> Vec<f64> {
    if opt.profile_model == Some(crate::profile::ProfileModel::FcjVoigt) {
        let Some(geometry) = opt.fcj_geometry else {
            return vec![f64::NAN; grid.x.len()];
        };
        let mut lines = Vec::new();
        visit_peaks(grid, scan, phase, p, zero, opt, |peak| {
            lines.push(crate::profile_sum::Line {
                center: peak.bragg,
                gaussian: peak.gaussian,
                lorentzian: peak.lorentzian,
                area: peak.area,
            })
        });
        // Native search guards prove geometric domain and resolution valid for
        // every allowed candidate, before coarse search or the solver starts.
        return crate::profile_sum::sum_prepared(
            &grid.x,
            &lines,
            |line| {
                crate::fcj::Kernel::new(line.center, zero, line.gaussian, line.lorentzian, geometry)
            },
            |x, kernel| {
                kernel
                    .as_ref()
                    .map_or(f64::NAN, |k| k.density(x).unwrap_or(f64::NAN))
            },
        );
    }
    if opt.profile_model.is_some() {
        let mut lines = Vec::new();
        visit_peaks(grid, scan, phase, p, zero, opt, |peak| {
            lines.push(crate::profile_sum::Line {
                center: peak.center,
                gaussian: peak.gaussian,
                lorentzian: peak.lorentzian,
                area: peak.area,
            });
        });
        return crate::profile_sum::sum(&grid.x, &lines, |offset, g, l| {
            match opt.profile_model {
                Some(crate::profile::ProfileModel::SplitVoigt) => {
                    crate::profile::split_voigt(offset, g, l, asymmetry)
                }
                _ => crate::profile::voigt(offset, g, l),
            }
            .unwrap_or(f64::NAN)
        });
    }
    let mut result = vec![0.0; grid.x.len()];
    visit_peaks(
        grid,
        scan,
        phase,
        p,
        zero,
        opt,
        |Peak {
             center,
             width,
             eta,
             area,
             ..
         }| {
            let half = (8.0 * width).min(10.0);
            let lower = grid.x.partition_point(|x| *x < center - half);
            let upper = grid.x.partition_point(|x| *x <= center + half);
            let gaussian_coef = area * (1.0 - eta) * 0.9394372787 / width;
            let lorentz_coef = area * eta * std::f64::consts::FRAC_2_PI / width;
            for (i, sample) in result.iter_mut().enumerate().take(upper).skip(lower) {
                let z2 = ((grid.x[i] - center) / width).powi(2);
                *sample += gaussian_coef * (-std::f64::consts::LN_2 * 4.0 * z2).exp()
                    + lorentz_coef / (1.0 + 4.0 * z2);
            }
        },
    );
    result
}

fn template(
    grid: &Grid,
    scan: &Scan,
    phases: &[Phase],
    c: &Component,
    zero: f64,
    opt: Options,
    asymmetry: f64,
) -> Template {
    grid.template(profile(
        grid,
        scan,
        &phases[c.phase],
        &c.p,
        zero,
        opt,
        asymmetry,
    ))
}
fn parameter_count(parts: &[Component], opt: Options) -> usize {
    parts.iter().map(|p| p.p.len() + 1).sum::<usize>() + usize::from(opt.zero_range > 0.0)
}
fn dictionary(grid: &Grid, scan: &Scan, phases: &[Phase], opt: Options) -> Vec<Vec<Variant>> {
    dictionary_for(grid, scan, phases, opt, None)
}

fn dictionary_for(
    grid: &Grid,
    scan: &Scan,
    phases: &[Phase],
    opt: Options,
    selected: Option<&[usize]>,
) -> Vec<Vec<Variant>> {
    phases
        .iter()
        .enumerate()
        .map(|(i, phase)| {
            if selected.is_some_and(|ids| !ids.contains(&i)) {
                return Vec::new();
            }
            let mut variants = Vec::new();
            let starts: [(f64, bool); 5] = [
                (0.0, false),
                (-0.035, false),
                (0.035, false),
                (-0.075, true),
                (0.075, true),
            ];
            for (shift, axial) in starts {
                for width in [0.13_f64, 0.42, 1.0, 2.0, 3.5] {
                    let mut p: Vec<_> = phase
                        .cell_groups
                        .iter()
                        .map(|indices| {
                            if indices[0] < 3 && (!axial || indices.contains(&2)) {
                                shift.clamp(-opt.cell_range, opt.cell_range)
                            } else {
                                0.0
                            }
                        })
                        .collect();
                    p.push(width.ln());
                    if uses_layered_profile(phase, opt) {
                        p.extend([width.ln(), 0.0]);
                    }
                    let c = Component { phase: i, p };
                    let t = template(grid, scan, phases, &c, 0.0, opt, 1.);
                    variants.push(Variant { part: c, t });
                }
            }
            variants
        })
        .collect()
}

fn seed_models(grid: &Grid, dict: &[Vec<Variant>], phases: &[Phase], opt: Options) -> Vec<Model> {
    let conflicts: Vec<Vec<bool>> = phases
        .iter()
        .map(|a| phases.iter().map(|b| a.same_prototype(b)).collect())
        .collect();
    let mut beam = vec![SearchModel {
        variants: Vec::new(),
        scales: Vec::new(),
        score: 0.0,
    }];
    let mut models = Vec::new();
    let count = opt.max_phases.min(dict.len());
    for _ in 0..count {
        let mut next = Vec::new();
        for parent in &beam {
            let old: Vec<_> = parent
                .variants
                .iter()
                .map(|&(i, j)| &dict[i][j].t)
                .collect();
            let residual = projected_residual(grid, &old, &parent.scales);
            for i in 0..dict.len() {
                if parent
                    .variants
                    .iter()
                    .any(|p| p.0 == i || conflicts[i][p.0])
                {
                    continue;
                }
                // Pick the best template of the new phase on the current residual.
                let (j, _) = dict[i]
                    .iter()
                    .enumerate()
                    .max_by(|(_, a), (_, b)| {
                        let gain = |v: &Variant| {
                            dot(&residual, &v.t.projection).max(0.0).powi(2) / v.t.norm.max(1e-15)
                        };
                        gain(a).total_cmp(&gain(b))
                    })
                    .unwrap();
                let mut choices = parent.variants.clone();
                choices.push((i, j));
                choices.sort_unstable();
                let t: Vec<_> = choices.iter().map(|&(i, j)| &dict[i][j].t).collect();
                let (scales, sse) = nnls(grid, &t);
                if scales.iter().any(|s| *s <= 0.0) {
                    continue;
                }
                let p: Vec<_> = choices
                    .iter()
                    .map(|&(i, j)| dict[i][j].part.clone())
                    .collect();
                let score = grid.score(sse, parameter_count(&p, opt));
                next.push(SearchModel {
                    variants: choices,
                    scales,
                    score,
                });
            }
        }
        next.sort_by(|a, b| a.score.total_cmp(&b.score));
        let mut used = std::collections::HashSet::new();
        next.retain(|c| used.insert(c.variants.iter().map(|v| v.0).collect::<Vec<_>>()));
        next.truncate(opt.beam);
        models.extend(next.iter().map(|c| start_model(dict, c)));
        beam = next;
    }
    models
}

fn start_model(dict: &[Vec<Variant>], candidate: &SearchModel) -> Model {
    Model {
        asymmetry: 1.,
        parts: candidate
            .variants
            .iter()
            .map(|&(i, j)| dict[i][j].part.clone())
            .collect(),
        zero: 0.0,
        scales: candidate.scales.clone(),
        score: candidate.score,
        sse: 0.0,
    }
}

fn fixed_seeds(
    grid: &Grid,
    dict: &[Vec<Variant>],
    phases: &[Phase],
    ids: &[usize],
    opt: Options,
) -> Vec<Model> {
    let keep = opt.beam.max(4);
    let mut beam = vec![SearchModel {
        variants: vec![],
        scales: vec![],
        score: grid.yy,
    }];
    let mut ids = ids.to_vec();
    ids.sort_unstable();
    for id in ids {
        let mut next = Vec::new();
        for parent in &beam {
            for variant in 0..dict[id].len() {
                let mut variants = parent.variants.clone();
                variants.push((id, variant));
                let templates: Vec<_> = variants.iter().map(|&(i, j)| &dict[i][j].t).collect();
                let (scales, sse) = nnls(grid, &templates);
                next.push(SearchModel {
                    variants,
                    scales,
                    score: sse,
                });
            }
        }
        next.sort_by(|a, b| a.score.total_cmp(&b.score));
        // Keep different starting compositions before filling slots by residual alone.
        let mut bins = std::collections::HashSet::new();
        let mut deferred = Vec::new();
        beam.clear();
        for s in next {
            let model = start_model(dict, &s);
            let bin: Vec<_> = weights(phases, &model)
                .iter()
                .map(|w| (w / 10.0).round() as u8)
                .collect();
            if bins.insert(bin) && beam.len() < keep {
                beam.push(s);
            } else {
                deferred.push(s);
            }
        }
        beam.extend(deferred.into_iter().take(keep.saturating_sub(beam.len())));
    }
    beam.iter().map(|s| start_model(dict, s)).collect()
}

fn limits(phase: &Phase, k: usize, opt: Options) -> (f64, f64, f64) {
    let groups = phase.cell_groups.len();
    if k < groups {
        if phase.cell_groups[k][0] < 3 {
            (-opt.cell_range, opt.cell_range, 0.024)
        } else {
            (-7.0, 7.0, 1.0)
        }
    } else if k == groups + 2 {
        (-0.46, 0.46, 0.18)
    } else {
        (
            crate::profile::MIN_SPECIMEN_WIDTH_DEG.ln(),
            7.0_f64.ln(),
            0.38,
        )
    }
}

fn refine(
    grid: &Grid,
    scan: &Scan,
    phases: &[Phase],
    mut model: Model,
    opt: Options,
    steps: &[f64],
    max_sweeps: usize,
) -> Model {
    let mut templates: Vec<_> = model
        .parts
        .iter()
        .map(|p| template(grid, scan, phases, p, model.zero, opt, model.asymmetry))
        .collect();
    let evaluate = |t: &[Template]| nnls(grid, &t.iter().collect::<Vec<_>>());
    (model.scales, model.sse) = evaluate(&templates);
    for &factor in steps {
        for _ in 0..max_sweeps {
            let before = model.sse;
            for i in 0..model.parts.len() {
                let phase = &phases[model.parts[i].phase];
                for k in (0..model.parts[i].p.len()).rev() {
                    let (lo, hi, delta) = limits(phase, k, opt);
                    let current = model.parts[i].p[k];
                    let mut best = None;
                    for value in [
                        (current - delta * factor).max(lo),
                        (current + delta * factor).min(hi),
                    ] {
                        if value == current {
                            continue;
                        }
                        let mut part = model.parts[i].clone();
                        part.p[k] = value;
                        if phase.cell(&part.p).reciprocal().is_none() {
                            continue;
                        }
                        let trial =
                            template(grid, scan, phases, &part, model.zero, opt, model.asymmetry);
                        let mut refs: Vec<_> = templates.iter().collect();
                        refs[i] = &trial;
                        let (scales, sse) = nnls(grid, &refs);
                        if sse < best.as_ref().map_or(model.sse, |(_, _, _, v)| *v) {
                            best = Some((part, trial, scales, sse));
                        }
                    }
                    if let Some((part, t, scales, sse)) = best {
                        templates[i] = t;
                        model.parts[i] = part;
                        model.scales = scales;
                        model.sse = sse;
                    }
                }
            }
            for shift in [
                (model.zero - 0.06 * factor).max(-opt.zero_range),
                (model.zero + 0.06 * factor).min(opt.zero_range),
            ] {
                if shift == model.zero {
                    continue;
                }
                let trial: Vec<_> = model
                    .parts
                    .iter()
                    .map(|p| template(grid, scan, phases, p, shift, opt, model.asymmetry))
                    .collect();
                let (scales, sse) = evaluate(&trial);
                if sse < model.sse {
                    templates = trial;
                    model.zero = shift;
                    model.scales = scales;
                    model.sse = sse;
                }
            }
            if before - model.sse <= 1e-7 * grid.yy.max(1e-12) {
                break;
            }
        }
    }
    model.score = grid.score(model.sse, parameter_count(&model.parts, opt));
    model
}

fn weights(phases: &[Phase], model: &Model) -> Vec<f64> {
    let mut w: Vec<_> = model
        .parts
        .iter()
        .zip(&model.scales)
        .map(|(p, &s)| {
            let phase = &phases[p.phase];
            s * phase.cell(&p.p).volume() / phase.mass_u
        })
        .collect();
    let sum = w.iter().sum::<f64>();
    if sum > 0.0 {
        for w in &mut w {
            *w *= 100.0 / sum;
        }
    }
    w
}

fn weight_range(
    id: usize,
    selected: f64,
    best: &Model,
    alternatives: &[Model],
    phases: &[Phase],
) -> [f64; 2] {
    alternatives
        .iter()
        .skip(1)
        .filter(|m| m.score - best.score <= CLOSE_SCORE)
        .map(|m| {
            m.parts
                .iter()
                .position(|p| p.phase == id || phases[p.phase].same_prototype(&phases[id]))
                .map_or(0.0, |i| weights(phases, m)[i])
        })
        .fold([selected, selected], |[lo, hi], w| [lo.min(w), hi.max(w)])
}

fn curves(
    grid: &Grid,
    scan: &Scan,
    phases: &[Phase],
    m: &Model,
    opt: Options,
) -> (Vec<f64>, Vec<f64>, Vec<Vec<f64>>) {
    let parts: Vec<Vec<f64>> = m
        .parts
        .iter()
        .zip(&m.scales)
        .map(|(p, s)| {
            profile(grid, scan, &phases[p.phase], &p.p, m.zero, opt, m.asymmetry)
                .into_iter()
                .map(|v| v * s)
                .collect()
        })
        .collect();
    let weighted_res: Vec<_> = grid
        .y
        .iter()
        .enumerate()
        .map(|(i, y)| (y - grid.base[i] - parts.iter().map(|p| p[i]).sum::<f64>()) * grid.sw[i])
        .collect();
    if let Some(bg) = grid.background_from_residual(&weighted_res) {
        let total = bg
            .iter()
            .enumerate()
            .map(|(i, b)| b + parts.iter().map(|p| p[i]).sum::<f64>())
            .collect();
        return (total, bg, parts);
    }
    let unmodelled = grid.project(&weighted_res);
    let bg: Vec<_> = weighted_res
        .iter()
        .zip(&unmodelled)
        .zip(&grid.sw)
        .zip(&grid.base)
        .map(|(((r, u), w), base)| base + (r - u) / w)
        .collect();
    let total: Vec<_> = grid
        .y
        .iter()
        .zip(&unmodelled)
        .zip(&grid.sw)
        .map(|((y, r), w)| y - r / w)
        .collect();
    (total, bg, parts)
}

pub fn check_reflections(
    scan: &Scan,
    phases: &[Phase],
    opt: Options,
    mixture: &[usize],
    target: usize,
) -> Result<ReflectionCheck> {
    crate::background::require_independent_background(
        scan.background_anchors.as_ref(),
        opt.anchored_background,
    )?;
    let baseline: Vec<_> = mixture.iter().copied().filter(|&id| id != target).collect();
    ensure!(
        mixture.contains(&target),
        "reflection check requires the target CIF"
    );
    let grid = Grid::new(scan, opt, 1)?;
    let nominal = |id: usize| {
        let phase = &phases[id];
        let mut p = vec![0.0; phase.cell_groups.len()];
        let width = 0.45_f64.ln();
        p.push(width);
        if uses_layered_profile(phase, opt) {
            p.extend([width, 0.0]);
        }
        let values = profile(&grid, scan, phase, &p, 0.0, opt, 1.);
        let mut lines = Vec::new();
        visit_peaks(&grid, scan, phase, &p, 0.0, opt, |peak| lines.push(peak));
        (values, lines)
    };
    let (target_profile, target_lines) = nominal(target);
    let mut overlap = vec![0.0_f64; grid.x.len()];
    let mut other_lines = Vec::new();
    for &id in &baseline {
        let (values, lines) = nominal(id);
        let max = values.iter().copied().fold(0.0, f64::max);
        if max <= 0.0 {
            continue;
        }
        for (o, p) in overlap.iter_mut().zip(values) {
            *o = o.max(p / max);
        }
        other_lines.extend(lines.into_iter().filter(|p| p.area / p.width > 0.05 * max));
    }
    let max = target_profile.iter().copied().fold(0.0, f64::max);
    let half = 0.75;
    let mut centers: Vec<_> = (1..grid.x.len() - 1)
        .filter_map(|i| {
            let x = grid.x[i];
            let h = target_profile[i];
            if h <= 0.0
                || grid.sw[i] == 0.
                || h < 0.10 * max
                || h < target_profile[i - 1]
                || h <= target_profile[i + 1]
                || x - half < grid.x[0]
                || x + half > *grid.x.last().unwrap()
            {
                return None;
            }
            Some((i, h / (1.0 + 8.0 * overlap[i])))
        })
        .collect();
    centers.sort_by(|a, b| b.1.total_cmp(&a.1));
    let mut picked = Vec::new();
    for (i, _) in centers {
        if picked
            .iter()
            .all(|&j: &usize| (grid.x[i] - grid.x[j]).abs() > 2.0 * half)
        {
            picked.push(i);
        }
        if picked.len() == 3 {
            break;
        }
    }
    picked.sort_unstable();
    let dx = (scan.x.last().unwrap() - scan.x[0]) / (scan.x.len() - 1) as f64;
    let stride = (0.070 / dx).round().max(1.0) as usize;
    let mut windows = Vec::new();
    for i in picked {
        let center = grid.x[i];
        let range = [center - half, center + half];
        let indices =
            grid.x.partition_point(|&x| x < range[0])..grid.x.partition_point(|&x| x <= range[1]);
        let effective: Vec<_> = indices.clone().filter(|&k| grid.sw[k] > 0.).collect();
        if effective.len() < 5 || grid.observations - effective.len() < 40 {
            continue;
        }
        let full = Grid::with_holdout(scan, opt, 1, Some(range))?;
        let coarse = Grid::with_holdout(scan, opt, stride, Some(range));
        let coarse = coarse.as_ref().unwrap_or(&full);
        let dict = dictionary_for(coarse, scan, phases, opt, Some(mixture));
        let fit = |ids: &[usize]| -> Result<Model> {
            fixed_seeds(coarse, &dict, phases, ids, opt)
                .into_iter()
                .map(|m| {
                    let m = refine(coarse, scan, phases, m, opt, COARSE_STEPS, 2);
                    refine(&full, scan, phases, m, opt, FULL_STEPS, 4)
                })
                .min_by(|a, b| a.sse.total_cmp(&b.sse))
                .context("unable to fit reflection training data")
        };
        let without = fit(&baseline)?;
        let with = fit(mixture)?;
        let j = with.parts.iter().position(|p| p.phase == target).unwrap();
        let (a, _, _) = curves(&full, scan, phases, &without, opt);
        let (b, _, components) = curves(&full, scan, phases, &with, opt);
        let weight_offset = scan.x.partition_point(|&x| x < opt.min_angle);
        let measure = |values: &[f64]| {
            effective
                .iter()
                .map(|&k| (full.y[k] - values[k]).powi(2) * scan.weights[k + weight_offset])
                .sum::<f64>()
        };
        let denominator = effective
            .iter()
            .map(|&k| full.y[k].powi(2) * scan.weights[k + weight_offset])
            .sum::<f64>();
        let sa = measure(&a);
        let sb = measure(&b);
        // Remove a local constant and slope from the residual and phase shape only for this descriptive statistic.
        // Both displayed predictions and the held-out Rwp keep their original, training-only backgrounds.
        let local = |values: Vec<f64>| {
            let n = effective.len() as f64;
            let centered: Vec<_> = effective.iter().map(|&k| full.x[k] - center).collect();
            let xmean = centered.iter().sum::<f64>() / n;
            let ymean = values.iter().sum::<f64>() / n;
            let slope = centered
                .iter()
                .zip(&values)
                .map(|(x, y)| (x - xmean) * (y - ymean))
                .sum::<f64>()
                / centered.iter().map(|x| (x - xmean).powi(2)).sum::<f64>();
            centered
                .iter()
                .zip(values)
                .map(|(x, y)| y - ymean - slope * (x - xmean))
                .collect::<Vec<_>>()
        };
        let residual = local(effective.iter().map(|&k| full.y[k] - a[k]).collect());
        let predicted = local(effective.iter().map(|&k| components[j][k]).collect());
        let norm = dot(&predicted, &predicted);
        let line = target_lines
            .iter()
            .filter(|p| (p.center - center).abs() < 0.3)
            .max_by(|a, b| (a.area / a.width).total_cmp(&(b.area / b.width)));
        let Some(line) = line else {
            continue;
        };
        windows.push(ReflectionWindow {
            center_deg: center,
            range_deg: range,
            hkl: line.hkl,
            nearest_other_peak_deg: other_lines
                .iter()
                .map(|p| (p.center - center).abs())
                .min_by(f64::total_cmp),
            other_nominal_relative_height: overlap[i],
            points: effective.len(),
            training_weight_pct: weights(phases, &with)[j],
            rwp_without_pct: 100.0 * (sa / denominator.max(1e-30)).sqrt(),
            rwp_with_pct: 100.0 * (sb / denominator.max(1e-30)).sqrt(),
            sse_improvement_pct: 100.0 * (sa - sb) / sa.max(1e-30),
            peak_shape_ratio: (norm > 1e-10).then(|| dot(&residual, &predicted) / norm),
            curves: indices
                .map(|k| [full.x[k], full.y[k], a[k], b[k]])
                .collect(),
        });
    }
    Ok(ReflectionCheck {
        phase: phases[target].name.clone(),
        comparison_phases: baseline.iter().map(|&i| phases[i].name.clone()).collect(),
        windows,
    })
}

#[derive(Clone, Copy)]
enum Variable {
    Zero,
    Profile(usize, usize),
    Scale(usize),
}
fn perturb(m: &mut Model, v: Variable, delta: f64) {
    match v {
        Variable::Zero => m.zero += delta,
        Variable::Profile(i, j) => m.parts[i].p[j] += delta,
        Variable::Scale(i) => m.scales[i] *= delta.exp(),
    }
}
fn derived(phases: &[Phase], m: &Model, lambda: f64, opt: Options) -> Vec<f64> {
    let weights = weights(phases, m);
    m.parts
        .iter()
        .zip(weights)
        .flat_map(|(c, w)| {
            let phase = &phases[c.phase];
            let j = phase.cell_groups.len();
            let d = |k: usize| 0.9 * lambda / (c.p[k].exp() * std::f64::consts::PI / 180.0);
            let mut out = Vec::from(phase.cell(&c.p).values());
            out.extend([
                d(j),
                if uses_layered_profile(phase, opt) {
                    d(j + 1)
                } else {
                    0.0
                },
                w,
            ]);
            out
        })
        .collect()
}

fn uncertainties(
    grid: &Grid,
    scan: &Scan,
    phases: &[Phase],
    m: &Model,
    opt: Options,
) -> Option<Vec<Option<f64>>> {
    // Block-robust local covariance. The 0.5° blocks retain short-range residual correlations.
    // Derivatives are taken with fitted scale factors held except for the relevant scale column.
    let mut vars = Vec::new();
    if opt.zero_range > 0.0 && m.zero.abs() < opt.zero_range - 0.002 {
        vars.push((Variable::Zero, 1e-3));
    }
    for (i, part) in m.parts.iter().enumerate() {
        let phase = &phases[part.phase];
        for (k, &p) in part.p.iter().enumerate() {
            let (lo, hi, _) = limits(phase, k, opt);
            if p > lo + 0.001 && p < hi - 0.001 {
                vars.push((Variable::Profile(i, k), 2e-4));
            }
        }
        if m.scales[i] > 0.0 {
            vars.push((Variable::Scale(i), 2e-4));
        }
    }
    let full_profile = |model: &Model| {
        let mut v = vec![0.0; grid.x.len()];
        for (part, scale) in model.parts.iter().zip(&model.scales) {
            let p = profile(
                grid,
                scan,
                &phases[part.phase],
                &part.p,
                model.zero,
                opt,
                model.asymmetry,
            );
            for (v, p) in v.iter_mut().zip(p) {
                *v += p * scale;
            }
        }
        v
    };
    let yp = full_profile(m);
    let weighted: Vec<_> = grid
        .y
        .iter()
        .zip(yp)
        .zip(&grid.base)
        .zip(&grid.sw)
        .map(|(((y, c), b), w)| (y - b - c) * w)
        .collect();
    let residual = grid.project(&weighted);
    let mut columns = Vec::new();
    let mut targets = Vec::new();
    for (var, step) in vars {
        let mut low = m.clone();
        let mut high = m.clone();
        perturb(&mut low, var, -step);
        perturb(&mut high, var, step);
        let l = full_profile(&low);
        let h = full_profile(&high);
        let v: Vec<_> = l
            .iter()
            .zip(h)
            .zip(&grid.sw)
            .map(|((l, h), w)| (h - l) * w / (2.0 * step))
            .collect();
        let j = grid.project(&v);
        let norm = dot(&j, &j).sqrt();
        if norm < 1e-6 {
            continue;
        }
        columns.push(j.into_iter().map(|x| x / norm).collect::<Vec<_>>());
        let l = derived(phases, &low, scan.radiation.wavelengths_a[0], opt);
        let h = derived(phases, &high, scan.radiation.wavelengths_a[0], opt);
        targets.push(
            h.iter()
                .zip(l)
                .map(|(h, l)| (h - l) / (2.0 * step * norm))
                .collect::<Vec<_>>(),
        );
    }
    let n = columns.len();
    if n == 0 {
        return None;
    }
    let gram = DMatrix::from_fn(n, n, |i, j| dot(&columns[i], &columns[j]));
    let eig = gram.symmetric_eigen();
    if eig.eigenvalues.min() < 1e-7 {
        return None;
    }
    let inv = &eig.eigenvectors
        * DMatrix::from_diagonal(&eig.eigenvalues.map(|v| 1.0 / v))
        * eig.eigenvectors.transpose();
    let mut meat = DMatrix::<f64>::zeros(n, n);
    let mut i = 0;
    let mut blocks = 0;
    while i < grid.x.len() {
        let j = grid.x.partition_point(|x| *x < grid.x[i] + 0.5);
        let v = DVector::from_iterator(n, columns.iter().map(|c| dot(&c[i..j], &residual[i..j])));
        meat += &v * v.transpose();
        blocks += 1;
        i = j;
    }
    if blocks <= n {
        return None;
    }
    let cov = (&inv * meat * inv) * (blocks as f64 / (blocks - n) as f64);
    Some(
        (0..m.parts.len() * 9)
            .map(|j| {
                let g = DVector::from_iterator(n, targets.iter().map(|d| d[j]));
                let v = g.dot(&(&cov * &g)).max(0.0).sqrt();
                (v.is_finite() && v > 0.0).then_some(v)
            })
            .collect(),
    )
}

pub fn run(scan: &Scan, phases: &[Phase], opt: Options, forced: Option<&[usize]>) -> Result<Fit> {
    run_with_refinement(scan, phases, opt, forced, None)
}
pub fn run_with_refinement(
    scan: &Scan,
    phases: &[Phase],
    opt: Options,
    forced: Option<&[usize]>,
    recipe: Option<refinement::RefinementInput<'_>>,
) -> Result<Fit> {
    let dx = (scan.x.last().unwrap() - scan.x[0]) / (scan.x.len() - 1) as f64;
    let stride = (0.070 / dx).round().max(1.0) as usize;
    let coarse = Grid::new(
        scan,
        Options {
            background_flex: if opt.anchored_background {
                0.0
            } else {
                opt.background_flex
            },
            ..opt
        },
        stride,
    )?;
    let full = Grid::new(scan, opt, 1)?;
    let dict = dictionary(&coarse, scan, phases, opt);
    let seeds = match forced {
        Some(ids) => fixed_seeds(&coarse, &dict, phases, ids, opt),
        None => seed_models(&coarse, &dict, phases, opt),
    };
    ensure!(
        !seeds.is_empty(),
        "no CIF model explains a positive part of the profile"
    );
    let starts_tried = seeds.len();
    let mut candidates: Vec<_> = seeds
        .into_iter()
        .map(|m| refine(&coarse, scan, phases, m, opt, COARSE_STEPS, 2))
        .collect();
    candidates.retain(|m| forced.is_some() || m.scales.iter().all(|&s| s > 0.0));
    candidates.sort_by(|a, b| a.score.total_cmp(&b.score));
    ensure!(
        !candidates.is_empty(),
        "no nonnegative phase combination survived refinement"
    );
    let mut finalists: Vec<_> = candidates
        .iter()
        .take(if forced.is_some() {
            opt.beam.max(4)
        } else {
            opt.beam.max(3)
        })
        .map(|m| refine(&full, scan, phases, m.clone(), opt, FULL_STEPS, 4))
        .collect();
    if forced.is_none()
        && !finalists.iter().any(|m| m.parts.len() == 1)
        && let Some(single) = candidates.iter().find(|m| m.parts.len() == 1)
    {
        finalists.push(refine(
            &full,
            scan,
            phases,
            single.clone(),
            opt,
            FULL_STEPS,
            4,
        ));
    }
    finalists.retain(|m| forced.is_some() || m.scales.iter().all(|&s| s > 0.0));
    if opt.anchored_background {
        finalists.retain(|m| {
            curves(&full, scan, phases, m, opt)
                .1
                .iter()
                .all(|b| b.is_finite() && *b >= -1e-9)
        });
    }
    finalists.sort_by(|a, b| a.score.total_cmp(&b.score));
    if let Some(candidate) = finalists.first() {
        let polished = refine(
            &full,
            scan,
            phases,
            candidate.clone(),
            opt,
            &[0.40, 0.20, 0.10, 0.05, 0.02, 0.008],
            24,
        );
        let valid_background = !opt.anchored_background
            || curves(&full, scan, phases, &polished, opt)
                .1
                .iter()
                .all(|b| b.is_finite() && *b >= -1e-9);
        if valid_background && polished.score < finalists[0].score {
            finalists[0] = polished;
            finalists.sort_by(|a, b| a.score.total_cmp(&b.score));
        }
    }
    let refinement_report = if let Some(input) = recipe {
        let mut refined = Vec::new();
        for model in &finalists {
            let (model, report) =
                refinement::refine_model(&full, scan, phases, model.clone(), opt, input)?;
            if !opt.anchored_background
                || curves(&full, scan, phases, &model, opt)
                    .1
                    .iter()
                    .all(|v| v.is_finite() && *v >= -1e-9)
            {
                refined.push((model, report));
            }
        }
        refined.sort_by(|a, b| a.0.score.total_cmp(&b.0.score));
        let report = refined.first().map(|(_, report)| report.clone());
        finalists = refined.into_iter().map(|(model, _)| model).collect();
        report
    } else {
        None
    };
    let best = finalists.first().context(
        "no model survived full-profile refinement with a nonnegative anchored background",
    )?;
    ensure!(
        best.scales.iter().any(|&s| s > 0.0),
        "no fitted phase has a positive scale"
    );
    let mut notes = Vec::new();
    let empirical = opt.profile_model == Some(crate::profile::ProfileModel::SplitVoigt);
    if opt.profile_model == Some(crate::profile::ProfileModel::FcjVoigt) {
        notes.push("XRD_FCJ_MODEL: Unit-area intrinsic Voigt convolved with fixed rectangular illuminated-sample and receiving-aperture FCJ geometry, assuming parallel axial incidence. Global zero is applied after the geometry. Input full heights are converted to half-height/radius ratios. This is not a full divergent-beam/Soller optics model or instrument attestation; sizes remain conditional on the supplied intrinsic Gaussian profile and zero microstrain. WPD retains its legacy profile.".into());
        if let Some(g) = opt.fcj_geometry {
            notes.push(format!(
                "FCJ: L = {} mm; 2S = {} mm; 2H = {} mm.",
                g.radius_mm, g.sample_height_mm, g.detector_height_mm
            ));
        }
    } else if empirical {
        notes.push("XRD_SPLIT_VOIGT_MODEL: Empirical unit-area two-piece Voigt with a common right/left half-width ratio. Widths refer to the symmetric base before deformation. This is not a physical axial-divergence correction; physical crystallite sizes are unavailable, including at ratio one. WPD retains its legacy profile.".into());
    } else if opt.profile_model.is_some() {
        notes.push("XRD_VOIGT_MODEL: Gaussian instrument profile convolved with Lorentzian specimen broadening. Unit-area line densities are evaluated across the selected grid; the existing finite reflection-centre search window remains ±10°. No finite-window area renormalization is applied. This symmetric model does not add microstrain separation or axial asymmetry; WPD retains its legacy profile.".into());
    }
    if let Some(path) = scan.meta.get("experimental_fixed_background_tsv") {
        notes.push(format!("Экспериментальный контроль: фон точно фиксирован по TSV {path}; параметры фонового сплайна не уточняются. Это условная проверка, не независимая оценка фона."));
    }
    let mut composition_sensitive = false;
    let profiles: Vec<_> = best
        .parts
        .iter()
        .map(|part| template(&full, scan, phases, part, best.zero, opt, best.asymmetry))
        .collect();
    for (i, a) in profiles.iter().enumerate() {
        for (j, b) in profiles.iter().enumerate().take(i) {
            let correlation = dot(&a.projection, &b.projection) / (a.norm * b.norm).sqrt();
            if correlation > 0.95 {
                composition_sensitive = true;
                notes.push(format!("Профили {} и {} после вычитания фона сильно коррелируют ({correlation:.3}); их отдельные доли ненадёжны.",
                    phases[best.parts[i].phase].name, phases[best.parts[j].phase].name));
            }
        }
    }
    if empirical {
        // An empirical deformation cannot separate physical sample/instrument broadening.
    } else if opt.instrument.is_none() {
        notes.push("Размеры D — кажущиеся по уширению. Приборная функция не задана, микродеформации не отделены.".into());
    } else {
        notes.push(
            "D оценены с заданной приборной функцией Caglioti при нулевой микродеформации.".into(),
        );
    }
    let alternative_options = Options {
        background: if opt.anchored_background {
            opt.background
        } else {
            opt.background * 1.45
        },
        background_flex: if opt.anchored_background {
            opt.background_flex * 1.25
        } else {
            opt.background_flex
        },
        ..opt
    };
    let alternative_grid = Grid::new(scan, alternative_options, 1)?;
    let bg_model = if let Some(input) = recipe {
        refinement::refine_model(
            &alternative_grid,
            scan,
            phases,
            best.clone(),
            alternative_options,
            input,
        )?
        .0
    } else {
        refine(
            &alternative_grid,
            scan,
            phases,
            best.clone(),
            alternative_options,
            FULL_STEPS,
            4,
        )
    };
    let bg_weights = weights(phases, &bg_model);
    let sigma = if refinement_report.is_some() {
        None
    } else {
        uncertainties(&full, scan, phases, best, opt)
    };
    if let Some(report) = &refinement_report {
        notes.push(format!("Управляемое уточнение bounded-lm-v1 после начального поиска {}: {:?}; ранг {}/{}. Прежние оценки σ без учёта новых ограничений не применяются.",report.warm_start,report.stop,report.rank,report.independent_ids.len()));
        if report.parameters.iter().any(|p| p.at_bound) {
            notes.push("Параметры управляемого уточнения достигли заданных границ; проверьте применимость модели.".into());
        }
    } else if sigma.is_none() {
        notes.push(
            "Матрица неопределённости плохо обусловлена. Значения σ для этого решения не оценены."
                .into(),
        );
    }
    if opt.zero_range > 0.0 && best.zero.abs() >= opt.zero_range - 0.002 {
        notes.push(
            "Поправка 2θ достигла границы поиска. Параметры ячеек чувствительны к калибровке."
                .into(),
        );
    }
    let d = derived(phases, best, scan.radiation.wavelengths_a[0], opt);
    let active_count = best.scales.iter().filter(|&&s| s > 0.0).count();
    let mut results = Vec::new();
    for (i, c) in best.parts.iter().enumerate() {
        let phase = &phases[c.phase];
        let boundary = c.p.iter().enumerate().any(|(j, p)| {
            let (lo, hi, _) = limits(phase, j, opt);
            *p <= lo + 0.001 || *p >= hi - 0.001
        });
        let e = |j| {
            if boundary || best.scales[i] <= 0.0 {
                None
            } else {
                sigma.as_ref().and_then(|s| s[i * 9 + j])
            }
        };
        if boundary {
            notes.push(format!("{}: параметр достиг границы поиска, стандартные неопределённости для фазы не приведены.",phase.name));
        }
        if best.scales[i] <= 0.0 {
            notes.push(format!(
                "{}: масштабный коэффициент равен нулю.",
                phase.name
            ));
        }
        let delta = (d[i * 9 + 8] - bg_weights[i]).abs();
        let nearby = weight_range(c.phase, d[i * 9 + 8], best, &finalists, phases);
        if delta > NOTICEABLE_WEIGHT_SHIFT_PP {
            composition_sensitive = true;
            notes.push(format!(
                "{}: контроль фоновой модели с повторным уточнением пиков сдвинул долю на {:.2} п. п.",
                phase.name, delta
            ));
        }
        if nearby[1] - nearby[0] > NOTICEABLE_WEIGHT_SHIFT_PP {
            composition_sensitive = true;
            notes.push(format!(
                "{}: при близких значениях критерия доля менялась от {:.2}% до {:.2}%.",
                phase.name, nearby[0], nearby[1]
            ));
        }
        let cell = phase.cell(&c.p);
        results.push(PhaseResult {
            name: phase.name.clone(),
            cif: phase.path.display().to_string(),
            space_group: phase.space_group.clone(),
            cell,
            cell_sigma: std::array::from_fn(e),
            volume_a3: cell.volume(),
            size_a: (!empirical).then_some(d[i * 9 + 6]),
            size_sigma_a: if empirical { None } else { e(6) },
            size_001_a: (!empirical && uses_layered_profile(phase, opt)).then_some(d[i * 9 + 7]),
            size_001_sigma_a: if !empirical && uses_layered_profile(phase, opt) {
                e(7)
            } else {
                None
            },
            weight_pct: d[i * 9 + 8],
            active: best.scales[i] > 0.0,
            weight_sigma_pp: if active_count == 1 { None } else { e(8) },
            weight_background_shift_pp: delta,
            weight_nearby_fit_range_pct: nearby,
            cif_diagnostics: phase.diagnostics.clone(),
        });
    }
    let (fit, background, contributions) = curves(&full, scan, phases, best, opt);
    let rwp = full.data_rwp(&fit);
    let background_diagnostics=full.anchors.as_ref().map(|set| {
        let value=|v:&[f64],x:f64| {
            let i=full.x.partition_point(|a|*a<x).clamp(1,full.x.len()-1);
            let f=((x-full.x[i-1])/(full.x[i]-full.x[i-1])).clamp(0.0,1.0);
            v[i-1]+f*(v[i]-v[i-1])
        };
        let inside=||set.anchors.iter().filter(|a|a.two_theta_deg>=full.x[0]&&a.two_theta_deg<=*full.x.last().unwrap());
        let initial=inside().map(|a|(value(&full.base,a.two_theta_deg)-a.level).abs()/a.tolerance).fold(0.0,f64::max);
        let shift=inside().map(|a|(value(&background,a.two_theta_deg)-value(&full.base,a.two_theta_deg)).abs()/a.tolerance).fold(0.0,f64::max);
        let final_error=set.anchors.iter().filter(|a|a.two_theta_deg>=full.x[0]&&a.two_theta_deg<=*full.x.last().unwrap()).map(|a|(value(&background,a.two_theta_deg)-a.level).abs()/a.tolerance).fold(0.0,f64::max);
        crate::background::Diagnostics{method:"positive starting B-spline with anchor and curvature restrained final corrections",source:set.source.clone(),reviewed:set.reviewed,anchors:set.anchors.clone(),maximum_initial_support_error_in_tolerances:initial,maximum_refined_shift_in_tolerances:shift,maximum_refined_support_error_in_tolerances:final_error,restraints_are_hard_bounds:false,relative_restraint_scale_pct:1.0}
    });
    if let Some(bg) = &background_diagnostics {
        if !bg.reviewed {
            notes.push("Опорные участки фона предложены автоматически и не проверены вручную; количественный состав условен.".into());
        }
        if bg.requires_review() {
            composition_sensitive = true;
            notes.push(format!("Фоновая модель отклоняется от опор: начальная ошибка {:.2}, сдвиг {:.2}, итоговая ошибка {:.2} заданных допусков. Ограничения мягкие; такой фон требует проверки.",bg.maximum_initial_support_error_in_tolerances,bg.maximum_refined_shift_in_tolerances,bg.maximum_refined_support_error_in_tolerances));
        }
    }
    if background.iter().any(|v| *v < 0.0) {
        notes.push(
            "Сплайн фона местами ниже нуля. Проверьте применимость фазовой модели и диапазон."
                .into(),
        );
    }
    let best_single = if best.parts.len() > 1 {
        finalists
            .iter()
            .find(|m| m.parts.len() == 1)
            .map(|m| curves(&full, scan, phases, m, opt).0)
    } else {
        None
    };
    let alternatives = candidates
        .iter()
        .take(8)
        .map(|m| Alternative {
            phases: m
                .parts
                .iter()
                .map(|p| phases[p.phase].name.clone())
                .collect(),
            screening_rwp_pct: coarse.data_rwp(&curves(&coarse, scan, phases, m, opt).0),
            score: m.score,
        })
        .collect();
    let refined_alternatives = finalists
        .iter()
        .map(|m| RefinedAlternative {
            phases: m
                .parts
                .iter()
                .map(|p| phases[p.phase].name.clone())
                .collect(),
            weights_pct: weights(phases, m),
            rwp_pct: full.data_rwp(&curves(&full, scan, phases, m, opt).0),
            delta_score: (m.score - best.score).max(0.0),
            zero_shift_deg: m.zero,
            selection_score: m.score,
            penalized_objective_sse: m.sse,
        })
        .collect();
    Ok(Fit {
        refinement: refinement_report,
        x: full.x.clone(),
        y: full.y.clone(),
        weights: full.sw.iter().map(|s| s * s).collect(),
        fit,
        background,
        best_single,
        contributions,
        phases: results,
        alternatives,
        refined_alternatives,
        background_check_rwp: alternative_grid.data_rwp(
            &curves(
                &alternative_grid,
                scan,
                phases,
                &bg_model,
                alternative_options,
            )
            .0,
        ),
        background_check_weights_pct: bg_weights,
        starts_tried,
        composition_sensitive,
        rwp,
        zero: best.zero,
        notes,
        background_initial: full.base.clone(),
        background_diagnostics,
        selection_score: best.score,
        penalized_objective_sse: best.sse,
        model: best.clone(),
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn masked_spline_background_is_finite_and_ignores_masked_values() {
        use super::*;
        let x: Vec<_> = (0..200).map(|i| 6. + i as f64 * 0.3).collect();
        let mut y: Vec<_> = x.iter().map(|x| 20. + x).collect();
        let mut weights = vec![1.; 200];
        for i in 50..81 {
            weights[i] = 0.;
            y[i] = 10000.;
        }
        let scan = Scan {
            bank: None,
            x: x.clone(),
            y,
            weights,
            radiation: crate::scan::Radiation {
                wavelengths_a: vec![1.5406],
                relative_intensity: vec![1.],
                source: "synthetic".into(),
            },
            meta: Default::default(),
            background_anchors: None,
            fixed_background: None,
        };
        let opt = Options {
            max_phases: 1,
            beam: 1,
            min_angle: 5.,
            max_angle: 75.,
            background: 6.,
            anchored_background: false,
            background_flex: 1.,
            cell_range: 0.,
            zero_range: 0.,
            layered: false,
            profile_model: None,
            fcj_geometry: None,
            instrument: None,
        };
        let grid = Grid::new(&scan, opt, 1).unwrap();
        let model = Model {
            asymmetry: 1.,
            parts: vec![],
            scales: vec![],
            zero: 0.,
            score: 0.,
            sse: 0.,
        };
        let (curve, background, _) = curves(&grid, &scan, &[], &model, opt);
        for ((&x, b), c) in x.iter().zip(background).zip(curve) {
            assert!((b - 20. - x).abs() < 1e-8);
            assert_eq!(b, c);
        }
        assert_eq!(grid.observations, 169);
        assert_eq!(grid.evidence, 169.);
    }
    #[test]
    fn supplied_fixed_background_is_preserved_exactly_without_spline_parameters() {
        use super::*;
        use crate::scan::Radiation;
        let x: Vec<f64> = (0..200).map(|i| 6.0 + i as f64 * 0.3).collect();
        let mut scan = Scan {
            bank: None,
            y: x.iter().map(|v| 200.0 + v).collect(),
            weights: vec![1.0; x.len()],
            x: x.clone(),
            radiation: Radiation {
                wavelengths_a: vec![1.5406],
                relative_intensity: vec![1.0],
                source: "test".into(),
            },
            meta: Default::default(),
            fixed_background: None,
            background_anchors: None,
        };
        let path = std::env::temp_dir().join(format!(
            "proshanov-fixed-background-test-{}.tsv",
            std::process::id()
        ));
        let data = "two_theta_deg\tbackground\n".to_owned()
            + &x.iter()
                .map(|v| format!("{v:.8}\t{:.8}\n", 20.0 + v))
                .collect::<String>();
        std::fs::write(&path, &data).unwrap();
        scan.meta.insert(
            "experimental_fixed_background_tsv".into(),
            path.to_string_lossy().into(),
        );
        let opt = Options {
            max_phases: 1,
            beam: 4,
            min_angle: 6.0,
            max_angle: 66.0,
            background: 4.0,
            anchored_background: false,
            background_flex: 1.0,
            cell_range: 0.12,
            zero_range: 0.15,
            layered: false,
            profile_model: None,
            fcj_geometry: None,
            instrument: None,
        };
        let grid = Grid::new(&scan, opt, 1).unwrap();
        assert!(
            grid.base
                .iter()
                .zip(&x)
                .all(|(b, v)| (b - (20.0 + v)).abs() < 1e-7),
            "a supplied curve was not retained"
        );
        assert!(
            grid.q.is_empty(),
            "fixed-background fit still has spline degrees of freedom"
        );
        let empty = Model {
            asymmetry: 1.,
            parts: vec![],
            zero: 0.0,
            scales: vec![],
            score: 0.0,
            sse: 0.0,
        };
        let (total, exported_background, _) = curves(&grid, &scan, &[], &empty, opt);
        assert!(
            exported_background
                .iter()
                .zip(&grid.base)
                .all(|(a, b)| (a - b).abs() < 1e-7),
            "exported structural background omitted the fixed baseline"
        );
        assert!(
            total
                .iter()
                .zip(&exported_background)
                .all(|(a, b)| (a - b).abs() < 1e-7),
            "total != background + phase contributions"
        );
        std::fs::write(&path, data.replace("26.00000000", "-26.00000000")).unwrap();
        assert!(
            Grid::new(&scan, opt, 1).is_err(),
            "a negative fixed background was accepted"
        );
        std::fs::remove_file(path).unwrap();
    }
    use super::*;
    use crate::{crystal::Reflection, scan::Radiation};
    use nalgebra::Vector3;

    #[test]
    fn anchored_background_does_not_absorb_an_unmodelled_broad_peak() {
        let x: Vec<f64> = (0..701).map(|i| 5.0 + 0.1 * i as f64).collect();
        let scan = Scan {
            bank: None,
            y: x.iter()
                .map(|x| 100.0 + x + 50.0 * (-0.5 * ((x - 30.0) / 6.0).powi(2)).exp())
                .collect(),
            weights: vec![1.0; x.len()],
            x,
            radiation: Radiation {
                wavelengths_a: vec![1.5406],
                relative_intensity: vec![1.0],
                source: "synthetic".into(),
            },
            meta: Default::default(),
            fixed_background: None,
            background_anchors: Some(crate::background::AnchorSet {
                anchors: [5.0, 15.0, 25.0, 40.0, 60.0, 75.0]
                    .into_iter()
                    .map(|x| crate::background::Anchor::new(x, 100.0 + x, 0.02))
                    .collect(),
                reviewed: true,
                independent_of_profile: true,
                source: "independent known baseline".into(),
            }),
        };
        let opt = Options {
            max_phases: 2,
            beam: 4,
            min_angle: 5.0,
            max_angle: 75.0,
            background: 10.0,
            anchored_background: true,
            background_flex: 1.0,
            cell_range: 0.12,
            zero_range: 0.15,
            layered: false,
            profile_model: None,
            fcj_geometry: None,
            instrument: None,
        };
        let grid = Grid::new(&scan, opt, 1).unwrap();
        let model = Model {
            asymmetry: 1.,
            parts: vec![],
            scales: vec![],
            zero: 0.0,
            score: 0.0,
            sse: 0.0,
        };
        let (_, bg, _) = curves(&grid, &scan, &[], &model, opt);
        assert!(
            (bg[250] - 130.0).abs() < 1.5,
            "background at broad maximum: {}",
            bg[250]
        );
        assert!(scan.y[250] - bg[250] > 48.0);
        let mut dependent = scan.clone();
        dependent
            .background_anchors
            .as_mut()
            .unwrap()
            .independent_of_profile = false;
        let error = check_reflections(&dependent, &[], opt, &[], 0)
            .err()
            .unwrap();
        assert!(error.to_string().contains("independent background"));
    }

    #[test]
    fn held_out_points_cannot_change_fitted_background_or_phase_scales() {
        let opt = Options {
            max_phases: 2,
            beam: 4,
            min_angle: 5.5,
            max_angle: 75.0,
            background: 10.0,
            anchored_background: false,
            background_flex: 1.0,
            cell_range: 0.12,
            zero_range: 0.15,
            layered: false,
            profile_model: None,
            fcj_geometry: None,
            instrument: None,
        };
        let x: Vec<_> = (0..1400).map(|i| 5.5 + i as f64 * 0.05).collect();
        let mut scan = Scan {
            bank: None,
            y: x.iter().map(|&a| 100.0 + 2.0 * a).collect(),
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
        let range = [12.0, 13.5];
        let grid = Grid::with_holdout(&scan, opt, 1, Some(range)).unwrap();
        let bg = Model {
            asymmetry: 1.,
            parts: vec![],
            scales: vec![],
            zero: 0.0,
            score: 0.0,
            sse: 0.0,
        };
        let original = curves(&grid, &scan, &[], &bg, opt).0;
        let peak: Vec<_> = grid
            .x
            .iter()
            .map(|x| (-0.5 * ((x - 14.0) / 0.3).powi(2)).exp())
            .collect();
        let scale = nnls(&grid, &[&grid.template(peak.clone())]);
        for (i, x) in scan
            .x
            .iter()
            .enumerate()
            .filter(|(_, x)| (range[0]..=range[1]).contains(x))
        {
            scan.y[i] = 1000.0 + 1000.0 * x;
            scan.weights[i] = 0.25;
        }
        let grid = Grid::with_holdout(&scan, opt, 1, Some(range)).unwrap();
        let perturbed = curves(&grid, &scan, &[], &bg, opt).0;
        assert_eq!(original, perturbed);
        assert_eq!(scale, nnls(&grid, &[&grid.template(peak)]));
        for (x, prediction) in grid.x.iter().zip(perturbed) {
            assert!((prediction - (100.0 + 2.0 * x)).abs() < 1e-8);
        }
    }

    #[test]
    fn blind_fit_recovers_a_synthetic_two_phase_mixture() {
        let opt = Options {
            max_phases: 3,
            beam: 4,
            min_angle: 5.5,
            max_angle: 75.0,
            background: 10.0,
            anchored_background: false,
            background_flex: 1.0,
            cell_range: 0.12,
            zero_range: 0.15,
            layered: false,
            profile_model: None,
            fcj_geometry: None,
            instrument: None,
        };
        let make_phase = |name: &str, a: f64, mass_u| Phase {
            name: name.into(),
            path: name.into(),
            space_group: "test".into(),
            elements: vec![],
            mass_u,
            base: Cell {
                a,
                b: a,
                c: a,
                alpha: 90.0,
                beta: 90.0,
                gamma: 90.0,
            },
            lines: [[1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [1.0, 1.0, 1.0]]
                .iter()
                .map(|hkl| Reflection {
                    hkl: Vector3::from_row_slice(hkl),
                    intensity: 10000.0 / hkl.iter().sum::<f64>(),
                })
                .collect(),
            cell_groups: vec![vec![0, 1, 2]],
            diagnostics: vec![],
        };
        let mut renamed = make_phase("renamed copy of A", 4.1, 200.0);
        renamed.path = "renamed copy.cif".into();
        let phases = [
            make_phase("A", 4.1, 200.0),
            make_phase("B", 5.7, 280.0),
            make_phase("C", 3.3, 330.0),
            renamed,
        ];
        let x: Vec<_> = (0..1400).map(|i| 5.5 + 0.05 * i as f64).collect();
        let mut scan = Scan {
            bank: None,
            y: vec![250.0; x.len()],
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
        let grid = Grid::new(&scan, opt, 1).unwrap();
        let width = 0.42_f64;
        let expected_size = 0.9 * 1.5406 / width.to_radians();
        for (phase, fraction) in phases.iter().zip([0.70, 0.30]) {
            let scale = 80.0 * fraction * phase.mass_u / phase.base.volume();
            let contribution = profile(&grid, &scan, phase, &[0.0, width.ln()], 0.0, opt, 1.);
            for (value, contribution) in scan.y.iter_mut().zip(contribution) {
                *value += scale * contribution;
            }
        }
        for (i, (y, w)) in scan.y.iter_mut().zip(&mut scan.weights).enumerate() {
            *y += (i as f64 * 1.213).sin() * 0.25;
            *w = 1.0 / *y;
        }
        let fit = run(&scan, &phases, opt, None).unwrap();
        assert_eq!(fit.phases.len(), 2);
        assert!(fit.refined_alternatives.iter().all(|m| {
            !m.phases.contains(&"A".to_owned())
                || !m.phases.iter().any(|p| p.starts_with("renamed"))
        }));
        for (name, wt) in [("A", 70.0), ("B", 30.0)] {
            let phase = fit
                .phases
                .iter()
                .find(|p| p.name == name || (name == "A" && p.name == "renamed copy of A"))
                .unwrap();
            assert!((phase.weight_pct - wt).abs() < 0.5);
            assert!((phase.size_a.unwrap() - expected_size).abs() < 1.0);
        }
        assert!(fit.rwp < 0.15);
        let fixed = run(&scan, &phases, opt, Some(&[1, 0])).unwrap();
        assert!(fixed.starts_tried >= 4);
        assert_eq!(fixed.refined_alternatives.len(), fixed.starts_tried);
        assert_eq!(fixed.phases[0].name, "A");
        assert!((fixed.phases[0].weight_pct - 70.0).abs() < 0.5);
        assert!((fixed.phases[1].weight_pct - 30.0).abs() < 0.5);
        assert!(fixed.rwp < 0.15);

        // Independently known baseline supports must retain the known mixture,
        // and reported Rwp must exclude the background-restraint pseudo-rows.
        scan.background_anchors = Some(crate::background::AnchorSet {
            anchors: [5.5, 15.0, 30.0, 50.0, 75.0]
                .into_iter()
                .map(|x| crate::background::Anchor::new(x, 250.0, 0.1))
                .collect(),
            reviewed: true,
            independent_of_profile: true,
            source: "known synthetic baseline".into(),
        });
        let anchored = run(
            &scan,
            &phases,
            Options {
                anchored_background: true,
                ..opt
            },
            None,
        )
        .unwrap();
        for (name, weight) in [("A", 70.0), ("B", 30.0)] {
            let p = anchored
                .phases
                .iter()
                .find(|p| p.name == name || name == "A" && p.name.starts_with("renamed"))
                .unwrap();
            assert!((p.weight_pct - weight).abs() < 0.5);
        }
        let measured = 100.0
            * (anchored
                .y
                .iter()
                .zip(&anchored.fit)
                .zip(&anchored.weights)
                .map(|((y, c), w)| w * (y - c).powi(2))
                .sum::<f64>()
                / anchored
                    .y
                    .iter()
                    .zip(&anchored.weights)
                    .map(|(y, w)| w * y * y)
                    .sum::<f64>())
            .sqrt();
        assert!((anchored.rwp - measured).abs() < 1e-10);
        assert!(anchored.rwp < 0.15);

        let check = validation::run(&scan, &phases, opt, &fit).unwrap();
        assert_eq!(check.tested_models.len(), 3);
        assert_eq!(check.phases.len(), 2);
        for p in &check.phases {
            let expected = if p.name == "B" { 30.0 } else { 70.0 };
            let [lo, hi] = p.background_range_pct;
            assert!((lo - expected).abs() < 0.5 && (hi - expected).abs() < 0.5);
            assert!(!p.sensitive);
            assert!(p.supported_windows >= 2);
        }
        let mut invalid = scan.clone();
        for y in &mut invalid.y {
            *y -= 260.0;
        }
        let anchors = invalid.background_anchors.as_mut().unwrap();
        for a in &mut anchors.anchors {
            a.level = 0.1;
            a.tolerance = 1000.0;
        }
        assert!(
            run(
                &invalid,
                &phases,
                Options {
                    anchored_background: true,
                    ..opt
                },
                Some(&[0, 1])
            )
            .is_err(),
            "negative anchored background must not be accepted"
        );
    }
}

//! Non-structural whole-pattern decomposition. Never evaluates atomic F².
//! Pawley: weighted nonnegative least squares. Le Bail: cyclic intensity sharing.
use crate::{
    CifInput, FitRequest, FitResult, PhaseCurve, Settings, background, crystal::Cell, profile,
};
use anyhow::{Context, Result, ensure};
use cifmi::{DiagnosticKind, SymOp, SymmetrySource};
use nalgebra::{DMatrix, DVector, Vector3};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    time::Instant,
};

mod long_pawley;
pub mod physical_pawley;
mod sharing_gap;
mod sharing_overlap;

const MAX_GROUPS: usize = 256;
const MAX_ELEMENTS: usize = 4_000_000;
const MAX_GRAM_WORK: usize = 120_000_000;
const INNER_LIMIT: usize = 5000;
const TOLERANCE: f64 = 1e-8;
const LONG_SHARING_GROUPS: usize = 1024;
const LONG_SHARING_POINTS: usize = 50_000;
// One work unit visits a column element in both passes of a complete sweep.
const LONG_SHARING_WORK: u64 = 26_000_000_000;

fn require_long_sharing_budget(n: usize, g: usize) -> Result<()> {
    let visits = (n as u64)
        .saturating_mul(g as u64)
        .saturating_mul(INNER_LIMIT as u64);
    ensure!(
        n > 0
            && n <= LONG_SHARING_POINTS
            && g > 0
            && g <= LONG_SHARING_GROUPS
            && visits <= LONG_SHARING_WORK,
        "XRD_DECOMPOSITION_LONG_SHARING_LIMIT: N={n}/{LONG_SHARING_POINTS}, G={g}/{LONG_SHARING_GROUPS}, N*G*{INNER_LIMIT}={visits}/{LONG_SHARING_WORK}; no groups or sweeps removed"
    );
    Ok(())
}

#[derive(Clone, Copy, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Method {
    Pawley,
    LeBail,
}
#[derive(Clone, Copy, PartialEq, Deserialize, Serialize)]
pub enum Solver {
    #[serde(rename = "large-fixed-v1")]
    LargeFixedV1,
    #[serde(rename = "large-fixed-le-bail-v1")]
    LargeFixedLeBailV1,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Recipe {
    pub method: Method,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub solver: Option<Solver>,
    #[serde(
        deserialize_with = "crate::wire::float",
        serialize_with = "crate::wire::write_float"
    )]
    pub gaussian_fwhm_deg: f64,
    #[serde(
        deserialize_with = "crate::wire::float",
        serialize_with = "crate::wire::write_float"
    )]
    pub lorentzian_fwhm_deg: f64,
    pub refine_cell: bool,
    pub refine_zero: bool,
    pub refine_width: bool,
}
#[derive(Serialize)]
pub struct PhaseReport {
    pub id: String,
    pub name: String,
    pub space_group: String,
    pub cell: Cell,
    pub diagnostics: Vec<String>,
}
#[derive(Serialize)]
pub struct GroupReport {
    pub id: String,
    pub phase_id: String,
    pub hkls: Vec<[i32; 3]>,
    pub two_theta_deg: f64,
    pub integrated_intensity: f64,
    pub sigma: Option<f64>,
    pub inseparable: bool,
}
#[derive(Debug, Serialize)]
pub struct Correlation {
    pub first: String,
    pub second: String,
    pub value: f64,
}
#[derive(Serialize)]
pub struct Report {
    pub method: Method,
    pub intensity_constraint: &'static str,
    pub stop: &'static str,
    pub iterations: usize,
    pub evaluations: usize,
    pub phases: Vec<PhaseReport>,
    pub groups: Vec<GroupReport>,
    pub intensity_rank: Option<usize>,
    pub intensity_condition: Option<f64>,
    pub correlations: Option<Vec<Correlation>>,
    pub gaussian_fwhm_deg: f64,
    pub lorentzian_fwhm_deg: f64,
    pub notes: Vec<String>,
}

/// Keep source order: the first Bragg-accessible line defines the reported
/// angle. Leave legacy mono/doublet arithmetic unchanged for existing fits.
fn spectrum(s: &Settings) -> Result<Vec<(f64, f64)>> {
    let Some(lines) = &s.radiation_lines else {
        return Ok(if let Some(w) = s.wavelength2.filter(|_| s.ratio > 0.) {
            vec![
                (s.wavelength, 1. / (1. + s.ratio)),
                (w, s.ratio / (1. + s.ratio)),
            ]
        } else {
            vec![(s.wavelength, 1.)]
        });
    };
    ensure!(
        (1..=5).contains(&lines.len()),
        "XRD_RADIATION_LINES: expected 1..5 fixed lines"
    );
    ensure!(
        s.wavelength == lines[0].wavelength_a && s.wavelength2.is_none() && s.ratio == 0.,
        "XRD_RADIATION_LINES: primary must match the first line; disable the legacy doublet"
    );
    let mut max = 0_f64;
    for (i, line) in lines.iter().enumerate() {
        ensure!(
            (0.1..=5.).contains(&line.wavelength_a)
                && line.relative_intensity.is_finite()
                && line.relative_intensity > 0.
                && !lines[..i]
                    .iter()
                    .any(|other| other.wavelength_a == line.wavelength_a),
            "XRD_RADIATION_LINES: expected distinct wavelengths in 0.1..5 Å and positive finite intensities"
        );
        max = max.max(line.relative_intensity);
    }
    // Scale before summation (the raw sum can overflow). Reject any line
    // lost to underflow, including when the scaled sum is greater than one.
    let waves: Vec<_> = lines
        .iter()
        .map(|line| (line.wavelength_a, line.relative_intensity / max))
        .collect();
    let total: f64 = waves.iter().map(|(_, weight)| weight).sum();
    ensure!(
        waves.iter().all(|(_, weight)| weight / total > 0.),
        "XRD_RADIATION_LINES: relative intensity underflow"
    );
    // Normalize only once, over the actual accessible subset in each column.
    Ok(waves)
}

pub fn validate(s: &Settings, structural_recipe: bool) -> Result<()> {
    let d = s
        .decomposition
        .as_ref()
        .context("XRD_DECOMPOSITION_RECIPE")?;
    ensure!(
        !s.wpd && !s.layered && !structural_recipe,
        "XRD_DECOMPOSITION_MODE: incompatible structural, layered or WPD mode"
    );
    if d.solver == Some(Solver::LargeFixedV1) {
        ensure!(
            d.method == Method::Pawley && !d.refine_cell && !d.refine_zero && !d.refine_width,
            "XRD_DECOMPOSITION_LONG_MODE: large-fixed-v1 requires Pawley with fixed cell, zero and widths"
        );
    }
    if d.solver == Some(Solver::LargeFixedLeBailV1) {
        ensure!(
            d.method == Method::LeBail && !d.refine_cell && !d.refine_zero && !d.refine_width,
            "XRD_DECOMPOSITION_LONG_SHARING_MODE: large-fixed-le-bail-v1 requires Le Bail with fixed cell, zero and widths"
        );
    }
    spectrum(s)?;
    ensure!(
        s.profile_model == Some(profile::ProfileModel::Voigt) && s.fcj_geometry.is_none(),
        "XRD_DECOMPOSITION_PROFILE: explicit symmetric Voigt required"
    );
    ensure!(
        [d.gaussian_fwhm_deg, d.lorentzian_fwhm_deg]
            .iter()
            .all(|v| v.is_finite() && (0. ..=7.).contains(v))
            && (profile::MIN_SPECIMEN_WIDTH_DEG..=7.)
                .contains(&(d.gaussian_fwhm_deg + d.lorentzian_fwhm_deg)),
        "XRD_DECOMPOSITION_WIDTH: component widths >=0, sum 0.045..7 degrees"
    );
    if let Some(a) = &s.anchors {
        ensure!(
            a.reviewed && a.independent_of_profile,
            "XRD_DECOMPOSITION_BACKGROUND: supplied supports must be reviewed and independent of profile"
        );
    }
    if let Some(instrument) = s.instrument {
        profile::validate_voigt_instrument(instrument, s.min_angle, s.max_angle, s.zero_range)?;
    }
    Ok(())
}

struct Phase {
    id: String,
    name: String,
    space_group: String,
    base: Cell,
    cell_groups: Vec<Vec<usize>>,
    families: Vec<[i32; 3]>,
    diagnostics: Vec<String>,
}
struct Group {
    phase: usize,
    hkls: Vec<[i32; 3]>,
    id: String,
}
fn opposite(h: [i32; 3]) -> [i32; 3] {
    h.map(|v| -v)
}
fn canonical(h: [i32; 3], ops: &[SymOp]) -> [i32; 3] {
    ops.iter()
        .flat_map(|op| {
            let v = op.apply_hkl(h);
            [v, opposite(v)]
        })
        .min()
        .unwrap()
}
fn absent(h: [i32; 3], ops: &[SymOp]) -> bool {
    // A non-unit phase of the little group forces F(h)=0 for ANY motif.
    ops.iter().any(|op| {
        op.apply_hkl(h) == h && {
            let cycles = (0..3)
                .map(|i| f64::from(h[i]) * op.translation[i])
                .sum::<f64>();
            (cycles - cycles.round()).abs() > 1e-7
        }
    })
}
fn phase_cell(phase: &Phase, values: &[f64]) -> Cell {
    let mut v = phase.base.values();
    for (group, &p) in phase.cell_groups.iter().zip(values) {
        for &i in group {
            v[i] = if i < 3 { v[i] * (1. + p) } else { v[i] + p };
        }
    }
    Cell::from_values(v)
}
fn cell_span(s: &Settings, index: usize) -> f64 {
    if !s.decomposition.as_ref().unwrap().refine_cell {
        0.
    } else if index < 3 {
        s.cell_range
    } else {
        (180. * s.cell_range).min(7.)
    }
}
fn symmetry_cell_groups(base: Cell, ops: &[SymOp]) -> Result<Vec<Vec<usize>>> {
    // CIFMI retains the *declared* number (possibly absent), not a resolved
    // number. Derive permitted conventional cell coordinates from operations,
    // rather than inferring the crystal system from an HM display string.
    let invariant = |cell: Cell| {
        let metric = cell.direct_metric();
        ops.iter().all(|op| {
            let rotation = nalgebra::Matrix3::from_fn(|i, j| f64::from(op.rotation[i][j]));
            let difference = rotation.transpose() * metric * rotation - metric;
            difference.norm() / metric.norm() < 1e-9
        })
    };
    let mut groups = Vec::new();
    for offset in [0, 3] {
        let mut used = 0;
        for size in 1..=3 {
            for mask in 1usize..8 {
                if mask.count_ones() as usize != size || mask & used != 0 {
                    continue;
                }
                let indices: Vec<_> = (0..3)
                    .filter(|i| mask & (1 << i) != 0)
                    .map(|i| i + offset)
                    .collect();
                let mut values = base.values();
                for &i in &indices {
                    if i < 3 {
                        values[i] *= 1.0001;
                    } else {
                        values[i] += 0.001;
                    }
                }
                if invariant(Cell::from_values(values)) {
                    groups.push(indices);
                    used |= mask;
                }
            }
        }
    }
    // Check that no independent metric degree was silently lost in an unusual
    // setting whose conventional coordinates require nonlinear coupling.
    let constraints = DMatrix::from_fn(ops.len() * 9, 6, |row, col| {
        let mut basis = nalgebra::Matrix3::<f64>::zeros();
        let (i, j) = [(0, 0), (1, 1), (2, 2), (0, 1), (0, 2), (1, 2)][col];
        basis[(i, j)] = 1.;
        basis[(j, i)] = 1.;
        let rotation = nalgebra::Matrix3::from_fn(|i, j| f64::from(ops[row / 9].rotation[i][j]));
        (rotation.transpose() * basis * rotation - basis)[(row % 9 / 3, row % 3)]
    });
    let svd = nalgebra::linalg::SVD::try_new(constraints, false, false, 1e-15, 2000)
        .context("XRD_DECOMPOSITION_CELL_SETTING: metric rank failed")?;
    let rank = svd.singular_values.iter().filter(|&&v| v > 1e-8).count();
    ensure!(
        groups.len() == 6 - rank,
        "XRD_DECOMPOSITION_CELL_SETTING: unsupported coupled conventional-cell setting; use fixed cell"
    );
    Ok(groups)
}
fn read_phase(input: &CifInput, s: &Settings, shortest_wave: f64) -> Result<Phase> {
    ensure!(
        input
            .text
            .lines()
            .filter(|l| l.trim_start().to_ascii_lowercase().starts_with("data_"))
            .count()
            == 1,
        "XRD_DECOMPOSITION_CIF: expected one data block"
    );
    let (structure, normalization) = crate::crystal::read_cif_with_vesta_fix(&input.text)
        .with_context(||format!("XRD_DECOMPOSITION_CIF: {} (current parser requires atom sites, never used for intensities)",input.name))?;
    ensure!(
        !matches!(structure.symmetry_source, SymmetrySource::P1),
        "XRD_DECOMPOSITION_SYMMETRY: explicit usable symmetry required"
    );
    ensure!(
        !structure.diagnostics.iter().any(|d| matches!(
            d.kind,
            DiagnosticKind::SettingChosen
                | DiagnosticKind::SpaceGroupMismatch
                | DiagnosticKind::CellSymmetryMismatch
        )),
        "XRD_DECOMPOSITION_SYMMETRY: ambiguous setting or inconsistent metric; supply explicit setting/operations and symmetry-consistent cell"
    );
    let base = Cell {
        a: structure.cell.a,
        b: structure.cell.b,
        c: structure.cell.c,
        alpha: structure.cell.alpha,
        beta: structure.cell.beta,
        gamma: structure.cell.gamma,
    };
    let metric = base.reciprocal().context("XRD_DECOMPOSITION_CELL")?;
    let cell_groups = if s.decomposition.as_ref().unwrap().refine_cell {
        symmetry_cell_groups(base, &structure.operations)?
    } else {
        Vec::new()
    };
    ensure!(
        !s.decomposition.as_ref().unwrap().refine_cell || !cell_groups.is_empty(),
        "XRD_DECOMPOSITION_CELL_SETTING: cannot infer independent cell coordinates"
    );
    // The full index box uses the largest direct edges and the minimum d-spacing.
    // A norm bound on direct-metric perturbations conservatively includes all
    // reflections entering the declared centre window anywhere in the cell box.
    let center_max = (s.max_angle + 10. + s.zero_range).min(178.);
    let qmax = 2. * (center_max.to_radians() / 2.).sin() / shortest_wave;
    let limits =
        [base.a, base.b, base.c].map(|a| (a * (1. + cell_span(s, 0)) * qmax).ceil() as i32);
    ensure!(
        limits.iter().all(|&v| v <= 160)
            && limits
                .iter()
                .map(|&v| i64::from(2 * v + 1))
                .product::<i64>()
                <= 2_500_000,
        "XRD_DECOMPOSITION_REFLECTION_LIMIT: cell/index box too large; narrow angle range"
    );
    let initial = base.direct_metric();
    let mut delta = nalgebra::Matrix3::<f64>::zeros();
    for corner in 0..(1usize << cell_groups.len()) {
        let values: Vec<_> = cell_groups
            .iter()
            .enumerate()
            .map(|(i, g)| {
                if corner & (1 << i) == 0 {
                    -cell_span(s, g[0])
                } else {
                    cell_span(s, g[0])
                }
            })
            .collect();
        let mut v = base.values();
        for (g, &p) in cell_groups.iter().zip(&values) {
            for &i in g {
                v[i] = if i < 3 { v[i] * (1. + p) } else { v[i] + p };
            }
        }
        let cell = Cell::from_values(v);
        ensure!(
            cell.reciprocal().is_some(),
            "XRD_DECOMPOSITION_CELL_BOUNDS: invalid cell at search corner"
        );
        let difference = cell.direct_metric() - initial;
        for i in 0..3 {
            for j in 0..3 {
                delta[(i, j)] = delta[(i, j)].max(difference[(i, j)].abs());
            }
        }
    }
    let qlimit2 = qmax * qmax * (1. + metric.norm() * delta.norm());
    let mut families = BTreeSet::new();
    for h in -limits[0]..=limits[0] {
        for k in -limits[1]..=limits[1] {
            for l in -limits[2]..=limits[2] {
                let hkl = [h, k, l];
                if hkl == [0, 0, 0] {
                    continue;
                }
                let vector = Vector3::new(f64::from(h), f64::from(k), f64::from(l));
                if vector.dot(&(metric * vector)) > qlimit2 {
                    continue;
                }
                if !absent(hkl, &structure.operations) {
                    families.insert(canonical(hkl, &structure.operations));
                    ensure!(
                        families.len() <= 32768,
                        "XRD_DECOMPOSITION_FAMILY_LIMIT: maximum 32768 symmetry families before exact grouping; narrow angle range"
                    );
                }
            }
        }
    }
    ensure!(
        !families.is_empty(),
        "XRD_DECOMPOSITION_REFLECTIONS: no allowed families"
    );
    let mut diagnostics: Vec<_> = structure
        .diagnostics
        .iter()
        .map(|d| d.message.clone())
        .collect();
    diagnostics.extend(normalization);
    diagnostics.push("Atomic sites are parsed only for CIF validation; no atomic F², occupancies or intensity pruning enter decomposition.".into());
    Ok(Phase {
        id: input.id.clone(),
        name: input.name.clone(),
        space_group: structure.space_group.hermann_mauguin.unwrap_or_else(|| {
            structure
                .space_group
                .number
                .map_or_else(|| "explicit operations".into(), |n| n.to_string())
        }),
        base,
        cell_groups,
        families: families.into_iter().collect(),
        diagnostics,
    })
}
fn q2(cell: Cell, h: [i32; 3]) -> Result<f64> {
    let v = Vector3::new(f64::from(h[0]), f64::from(h[1]), f64::from(h[2]));
    Ok(v.dot(&(cell.reciprocal().context("XRD_DECOMPOSITION_CELL")? * v)))
}
fn require_dense_budget(points: usize, groups: usize) -> Result<()> {
    let n = points as u64;
    let g = groups as u64;
    let elements = n.saturating_mul(g);
    let gram_work = elements.saturating_mul(g);
    let code = if groups > MAX_GROUPS {
        "XRD_DECOMPOSITION_GROUP_LIMIT"
    } else if elements > MAX_ELEMENTS as u64 || gram_work > MAX_GRAM_WORK as u64 {
        "XRD_DECOMPOSITION_MATRIX_LIMIT"
    } else {
        return Ok(());
    };
    anyhow::bail!(
        "{code}: N={n}; G={g}/{MAX_GROUPS}; N*G={elements}/{MAX_ELEMENTS}; N*G^2={gram_work}/{MAX_GRAM_WORK}"
    )
}

/// Index positive finite q² by their naturally ordered IEEE bits. A group
/// keeps the earliest matching representative, not the closest q²; this
/// preserves the legacy treatment of non-transitive tolerance chains.
fn matching_group(index: &BTreeMap<u64, usize>, q: f64) -> Option<usize> {
    let span = 2e-11 * q.max(1e-12);
    index
        .range((q - span).max(0.).to_bits()..=(q + span).to_bits())
        .filter_map(|(&bits, &bin)| {
            let other = f64::from_bits(bits);
            ((q - other).abs() <= 1e-11 * q.max(other).max(1e-12)).then_some(bin)
        })
        .min()
}

fn groups(phases: &[Phase]) -> Result<Vec<Group>> {
    let mut groups = Vec::new();
    for (index, phase) in phases.iter().enumerate() {
        // Merge exact same-phase powder coincidences only if they cannot split
        // under any active cell coordinate. Across-phase identities stay separate.
        let merge_accidental =
            phase.cell_groups.is_empty() || phase.cell_groups == vec![vec![0, 1, 2]];
        let mut bins: Vec<Vec<[i32; 3]>> = Vec::new();
        if merge_accidental {
            // Complete bounded family set, never a partial set cut at MAX_GROUPS.
            // Reuse the fixed metric for grouping; profile geometry still uses q2().
            let reciprocal = phase.base.reciprocal().context("XRD_DECOMPOSITION_CELL")?;
            let mut by_q = BTreeMap::new();
            for &h in &phase.families {
                let v = Vector3::new(f64::from(h[0]), f64::from(h[1]), f64::from(h[2]));
                let q = v.dot(&(reciprocal * v));
                ensure!(q.is_finite() && q > 0., "XRD_DECOMPOSITION_CELL");
                if let Some(bin) = matching_group(&by_q, q) {
                    bins[bin].push(h);
                } else {
                    by_q.insert(q.to_bits(), bins.len());
                    bins.push(vec![h]);
                }
            }
        } else {
            // Accidental coincidences can split when several coordinates vary.
            bins.extend(phase.families.iter().map(|&h| vec![h]));
        }
        for hkls in bins {
            let h = hkls[0];
            groups.push(Group {
                phase: index,
                id: format!("{}/h{},{},{}", phase.id, h[0], h[1], h[2]),
                hkls,
            });
        }
    }
    Ok(groups)
}

struct Inner {
    areas: Vec<f64>,
    iterations: usize,
    converged: bool,
    last_sharing_step: Option<(f64, f64)>,
}
/// Bounded active-set NNLS polish for nearly parallel columns. The cyclic
/// solver remains the fast path; restarting the polish from zero avoids
/// inheriting a dense, rank-deficient support. Do not accept an uncertified
/// or singular reduced solve.
fn polish_pawley(gram: &[Vec<f64>], rhs: &[f64], tolerance: f64) -> Option<(Vec<f64>, usize)> {
    let n = rhs.len();
    let mut a = vec![0.0_f64; n];
    let mut passive = vec![false; n];
    let mut solves = 0;
    loop {
        let gradient = |j: usize| rhs[j] - gram[j].iter().zip(&a).map(|(g, v)| g * v).sum::<f64>();
        let entering = (0..n)
            .filter(|&j| !passive[j])
            .map(|j| (j, gradient(j)))
            .filter(|&(_, g)| g > tolerance)
            .max_by(|a, b| a.1.total_cmp(&b.1));
        let Some((j, _)) = entering else {
            return Some((a, solves));
        };
        passive[j] = true;
        loop {
            let ids: Vec<_> = (0..n).filter(|&j| passive[j]).collect();
            let m = ids.len();
            if m > 64 || solves == 128 {
                return None;
            }
            solves += 1;
            let block = DMatrix::from_fn(m, m, |i, j| gram[ids[i]][ids[j]]);
            let z = block
                .cholesky()?
                .solve(&DVector::from_fn(m, |i, _| rhs[ids[i]]));
            if !z.iter().all(|v| v.is_finite()) {
                return None;
            }
            if z.iter().all(|v| *v > 0.) {
                for (i, &id) in ids.iter().enumerate() {
                    a[id] = z[i];
                }
                break;
            }
            let (step, hit) = ids
                .iter()
                .enumerate()
                .filter(|&(i, _)| z[i] <= 0.)
                .map(|(i, &id)| {
                    (
                        if a[id] == 0. {
                            0.
                        } else {
                            a[id] / (a[id] - z[i])
                        },
                        id,
                    )
                })
                .min_by(|a, b| a.0.total_cmp(&b.0))?;
            for (i, &id) in ids.iter().enumerate() {
                a[id] = (a[id] + step * (z[i] - a[id])).max(0.);
                if id == hit || a[id] == 0. {
                    a[id] = 0.;
                    passive[id] = false;
                }
            }
        }
    }
}

fn pawley(columns: &[Vec<f64>], target: &[f64], weights: &[f64]) -> Inner {
    let n = columns.len();
    let scales: Vec<_> = columns
        .iter()
        .map(|c| {
            c.iter()
                .zip(weights)
                .map(|(v, w)| v * v * w)
                .sum::<f64>()
                .sqrt()
        })
        .collect();
    let mut gram = vec![vec![0.; n]; n];
    let rhs: Vec<_> = columns
        .iter()
        .enumerate()
        .map(|(j, c)| {
            if scales[j] > 0. {
                c.iter()
                    .zip(target)
                    .zip(weights)
                    .map(|((v, y), w)| v * y * w)
                    .sum::<f64>()
                    / scales[j]
            } else {
                0.
            }
        })
        .collect();
    for i in 0..n {
        for j in 0..=i {
            let value = if scales[i] > 0. && scales[j] > 0. {
                columns[i]
                    .iter()
                    .zip(&columns[j])
                    .zip(weights)
                    .map(|((a, b), w)| a * b * w)
                    .sum::<f64>()
                    / (scales[i] * scales[j])
            } else {
                0.
            };
            gram[i][j] = value;
            gram[j][i] = value;
        }
    }
    let mut a = vec![0.; n];
    let mut gradient = rhs.clone();
    let tolerance = TOLERANCE * rhs.iter().map(|v| v.abs()).fold(0., f64::max);
    for iteration in 0..INNER_LIMIT {
        for j in 0..n {
            if gram[j][j] > 0. {
                let next = (a[j] + gradient[j] / gram[j][j]).max(0.);
                let change = next - a[j];
                a[j] = next;
                for i in 0..n {
                    gradient[i] -= gram[i][j] * change;
                }
            }
        }
        let kkt = (0..n)
            .map(|j| {
                if a[j] > 0. {
                    gradient[j].abs()
                } else {
                    gradient[j].max(0.)
                }
            })
            .fold(0., f64::max);
        if kkt <= tolerance {
            return Inner {
                areas: a
                    .iter()
                    .zip(&scales)
                    .map(|(a, s)| if *s > 0. { a / s } else { 0. })
                    .collect(),
                iterations: iteration + 1,
                converged: true,
                last_sharing_step: None,
            };
        }
    }
    if let Some((polished, solves)) = polish_pawley(&gram, &rhs, tolerance) {
        let to_areas = |a: &[f64]| -> Vec<f64> {
            a.iter()
                .zip(&scales)
                .map(|(a, s)| if *s > 0. { a / s } else { 0. })
                .collect()
        };
        let residual = |areas: &[f64]| -> Vec<f64> {
            target
                .iter()
                .enumerate()
                .map(|(i, y)| {
                    y - columns
                        .iter()
                        .zip(areas)
                        .map(|(c, a)| c[i] * a)
                        .sum::<f64>()
                })
                .collect()
        };
        let candidate = to_areas(&polished);
        let residuals = residual(&candidate);
        // Certify against the original weighted columns, not just the
        // normal equations used to obtain the candidate.
        let kkt = scales.iter().enumerate().all(|(j, scale)| {
            if *scale == 0. {
                return true;
            }
            let g = columns[j]
                .iter()
                .zip(&residuals)
                .zip(weights)
                .map(|((v, r), w)| v * r * w)
                .sum::<f64>()
                / scale;
            g.is_finite()
                && if candidate[j] > 0. {
                    g.abs() <= tolerance
                } else {
                    g <= tolerance
                }
        });
        let objective = |r: &[f64]| r.iter().zip(weights).map(|(r, w)| r * r * w).sum::<f64>();
        let score = objective(&residuals);
        let previous = objective(&residual(&to_areas(&a)));
        if kkt && score.is_finite() && score <= previous * (1. + 1e-12) {
            return Inner {
                areas: candidate,
                iterations: INNER_LIMIT + solves,
                converged: true,
                last_sharing_step: None,
            };
        }
    }
    Inner {
        areas: a
            .iter()
            .zip(scales)
            .map(|(a, s)| if s > 0. { a / s } else { 0. })
            .collect(),
        iterations: INNER_LIMIT,
        converged: false,
        last_sharing_step: None,
    }
}
fn sharing_profile_step(
    columns: &[Vec<f64>],
    weights: &[f64],
    calculated: &[f64],
    previous: &[f64],
    next: &[f64],
) -> f64 {
    let delta: Vec<_> = next.iter().zip(previous).map(|(n, a)| n - a).collect();
    let (shift, norm) = weights
        .iter()
        .zip(calculated)
        .enumerate()
        .filter(|&(_, (&weight, _))| weight > 0.)
        .fold(
            (0.0_f64, 0.0_f64),
            |(shift, norm), (i, (&weight, &model))| {
                let step = columns
                    .iter()
                    .zip(&delta)
                    .map(|(c, d)| c[i] * d)
                    .sum::<f64>();
                let scale = weight.sqrt();
                (shift.hypot(step * scale), norm.hypot(model * scale))
            },
        );
    if norm == 0. {
        if shift == 0. { 0. } else { f64::INFINITY }
    } else {
        shift / norm
    }
}

struct SharingRows {
    measure: Vec<f64>,
    positive: Vec<f64>,
}

// Exact binary64 multiplication for a positive subnormal area, in units of
// the smallest positive subnormal. Preserve round-to-nearest, ties-to-even;
// in particular, never drop an entire reflection merely because its area is tiny.
fn positive_subnormal_product(point: f64, area_bits: u64) -> f64 {
    const HIDDEN: u64 = 1 << 52;
    let bits = point.to_bits();
    let exponent = (bits >> 52) as u32;
    if exponent == 0 {
        // Both factors are subnormal or +0, so the positive product rounds to +0.
        return 0.;
    }
    // Includes negative values, NaNs, infinities, and very large normal
    // values. Retain the native operation for these and for normal results.
    if exponent >= 1075 {
        return point * f64::from_bits(area_bits);
    }
    let shift = 1075 - exponent;
    if shift >= 106 {
        return 0.;
    }
    let significand = HIDDEN | (bits & (HIDDEN - 1));
    let product = u128::from(area_bits) * u128::from(significand);
    let whole = product >> shift;
    if whole >= u128::from(HIDDEN) {
        return point * f64::from_bits(area_bits);
    }
    let half = 1_u128 << (shift - 1);
    let low = product & ((half << 1) - 1);
    let increment = low > half || (low == half && whole & 1 == 1);
    f64::from_bits(whole as u64 + u64::from(increment))
}

fn sharing_sweep(
    columns: &[Vec<f64>],
    areas: &[f64],
    denominators: &[f64],
    rows: &SharingRows,
    calculated: &mut [f64],
    next: &mut [f64],
    checked: bool,
) {
    // Match f64::sum's identity and visit columns in the original order.
    // Contiguous rows let the compiler vectorize across unrelated points,
    // without reassociating the sum of components for any individual point.
    calculated.fill(-0.);
    for (column, area) in columns.iter().zip(areas) {
        let bits = area.to_bits();
        if checked && (1..(1_u64 << 52)).contains(&bits) {
            for (sum, &point) in calculated.iter_mut().zip(column) {
                *sum += positive_subnormal_product(point, bits);
            }
        } else {
            for (sum, point) in calculated.iter_mut().zip(column) {
                *sum += point * area;
            }
        }
    }
    for (((next, column), area), denominator) in
        next.iter_mut().zip(columns).zip(areas).zip(denominators)
    {
        *next = if *denominator > 0. {
            area * column
                .iter()
                .zip(&rows.measure)
                .zip(&rows.positive)
                .zip(&*calculated)
                .map(|(((point, measure), positive), model)| {
                    if *model > 0. {
                        measure * point * positive / model
                    } else {
                        0.
                    }
                })
                .sum::<f64>()
                / denominator
        } else {
            0.
        };
    }
}

fn le_bail(columns: &[Vec<f64>], target: &[f64], weights: &[f64], dx: &[f64]) -> Inner {
    le_bail_run(columns, target, weights, dx, false)
        .expect("legacy sharing has no new failure paths")
}

fn le_bail_run(
    columns: &[Vec<f64>],
    target: &[f64],
    weights: &[f64],
    dx: &[f64],
    checked: bool,
) -> Result<Inner> {
    let denominators: Vec<_> = columns
        .iter()
        .map(|c| {
            c.iter()
                .zip(weights)
                .zip(dx)
                .map(|((a, w), dx)| a * w * dx)
                .sum::<f64>()
        })
        .collect();
    let signal = target
        .iter()
        .zip(dx)
        .zip(weights)
        .map(|((y, d), w)| if *w > 0. { y.max(0.) * d } else { 0. })
        .sum::<f64>();
    let mut a = vec![(signal / columns.len().max(1) as f64).max(1.); columns.len()];
    let rows = SharingRows {
        measure: weights.iter().zip(dx).map(|(w, d)| w * d).collect(),
        positive: target.iter().map(|y| y.max(0.)).collect(),
    };
    if checked {
        ensure!(
            signal.is_finite()
                && target.iter().all(|v| v.is_finite())
                && denominators
                    .iter()
                    .chain(&rows.measure)
                    .chain(&rows.positive)
                    .all(|v| v.is_finite() && *v >= 0.),
            "XRD_DECOMPOSITION_LONG_SHARING_NUMERIC: input or support overflow"
        );
    }
    let mut calculated = vec![0.; target.len()];
    let mut next = vec![0.; columns.len()];
    let mut last_sharing_step = None;
    for iteration in 0..INNER_LIMIT {
        sharing_sweep(
            columns,
            &a,
            &denominators,
            &rows,
            &mut calculated,
            &mut next,
            checked,
        );
        if checked {
            ensure!(
                next.iter()
                    .chain(&calculated)
                    .all(|v| v.is_finite() && *v >= 0.),
                "XRD_DECOMPOSITION_LONG_SHARING_NUMERIC: sharing sweep overflow"
            );
        }
        let change = next
            .iter()
            .zip(&a)
            .map(|(n, a)| (n - a).abs() / n.abs().max(a.abs()).max(1.))
            .fold(0., f64::max);
        if (checked && (change <= TOLERANCE || iteration + 1 == INNER_LIMIT))
            || (iteration + 1 == INNER_LIMIT && change > TOLERANCE)
        {
            let profile_step = sharing_profile_step(columns, weights, &calculated, &a, &next);
            last_sharing_step = Some((change, profile_step));
        }
        std::mem::swap(&mut a, &mut next);
        if change <= TOLERANCE {
            return Ok(Inner {
                areas: a,
                iterations: iteration + 1,
                converged: true,
                last_sharing_step,
            });
        }
    }
    Ok(Inner {
        areas: a,
        iterations: INNER_LIMIT,
        converged: false,
        last_sharing_step,
    })
}

fn geometry_parameters(phases: &[Phase], s: &Settings) -> Vec<crate::parameters::ParameterSpec> {
    let d = s.decomposition.as_ref().unwrap();
    let mut specs = Vec::new();
    let mut add = |id: String, value: f64, lower: f64, upper: f64, scale: f64, refine: bool| {
        specs.push(crate::parameters::ParameterSpec {
            id,
            label: "Decomposition geometry".into(),
            unit: "".into(),
            value,
            lower,
            upper,
            scale,
            refine: refine && lower < upper,
        });
    };
    for phase in phases {
        for (j, g) in phase.cell_groups.iter().enumerate() {
            let span = cell_span(s, g[0]);
            add(
                format!("phase/{}/cell/{j}", phase.id),
                0.,
                -span,
                span,
                if g[0] < 3 { 0.005 } else { 0.25 },
                d.refine_cell,
            );
        }
    }
    add(
        "global/zero".into(),
        0.,
        -s.zero_range,
        s.zero_range,
        0.05,
        d.refine_zero,
    );
    let width = d.gaussian_fwhm_deg + d.lorentzian_fwhm_deg;
    add(
        "global/width".into(),
        width,
        profile::MIN_SPECIMEN_WIDTH_DEG,
        7.,
        0.1,
        d.refine_width,
    );
    add(
        "global/gaussian-fraction".into(),
        d.gaussian_fwhm_deg / width,
        0.,
        1.,
        0.1,
        d.refine_width,
    );
    specs
}
fn geometry(phases: &[Phase], s: &Settings, values: &[f64]) -> (Vec<Cell>, f64, f64, f64) {
    let mut offset = 0;
    let cells = phases
        .iter()
        .map(|p| {
            let cell = phase_cell(p, &values[offset..offset + p.cell_groups.len()]);
            offset += p.cell_groups.len();
            cell
        })
        .collect();
    let d = s.decomposition.as_ref().unwrap();
    let (g, l) = if d.refine_width {
        (
            values[offset + 1] * values[offset + 2],
            values[offset + 1] * (1. - values[offset + 2]),
        )
    } else {
        (d.gaussian_fwhm_deg, d.lorentzian_fwhm_deg)
    };
    (cells, values[offset], g, l)
}
fn angle(q2: f64, wavelength: f64) -> Option<f64> {
    let value = wavelength * q2.sqrt() / 2.;
    (value > 0. && value < 1.).then(|| 2. * value.asin().to_degrees())
}
fn first_angle(q2: f64, waves: &[(f64, f64)]) -> Option<f64> {
    waves.iter().find_map(|&(wave, _)| angle(q2, wave))
}
fn columns(
    problem: &Problem<'_>,
    cells: &[Cell],
    zero: f64,
    g: f64,
    l: f64,
) -> Result<Vec<Vec<f64>>> {
    let (groups, x, s) = (problem.groups, problem.x, problem.settings);
    groups
        .iter()
        .map(|group| {
            let q = q2(cells[group.phase], group.hkls[0])?;
            let mut column = vec![0.; x.len()];
            let accessible: Vec<_> = problem
                .waves
                .iter()
                .filter_map(|&(wave, fraction)| angle(q, wave).map(|center| (center, fraction)))
                .collect();
            let total_fraction: f64 = accessible.iter().map(|(_, fraction)| fraction).sum();
            for (center, fraction) in accessible {
                let fraction = fraction / total_fraction;
                let variance = s.instrument.map_or(0., |c| {
                    profile::instrument_variance(c, (center.to_radians() / 2.).tan())
                });
                ensure!(
                    variance.is_finite() && variance >= 0.,
                    "XRD_DECOMPOSITION_INSTRUMENT: variance negative at reflection centre"
                );
                let width = (g * g + variance).sqrt();
                for (value, &x) in column.iter_mut().zip(x) {
                    *value += fraction * profile::voigt(x - center - zero, width, l)?;
                }
            }
            Ok(column)
        })
        .collect()
}
struct Evaluation {
    columns: Vec<Vec<f64>>,
    inner: Inner,
    residual: Vec<f64>,
}
struct Problem<'a> {
    groups: &'a [Group],
    waves: &'a [(f64, f64)],
    phases: &'a [Phase],
    settings: &'a Settings,
    x: &'a [f64],
    target: &'a [f64],
    weights: &'a [f64],
    dx: &'a [f64],
}
impl Problem<'_> {
    fn evaluate(&self, values: &[f64]) -> Result<Evaluation> {
        let (cells, zero, g, l) = geometry(self.phases, self.settings, values);
        let columns = columns(self, &cells, zero, g, l)?;
        let inner = match self.settings.decomposition.as_ref().unwrap().method {
            Method::Pawley => pawley(&columns, self.target, self.weights),
            Method::LeBail => le_bail(&columns, self.target, self.weights, self.dx),
        };
        ensure!(
            inner.areas.iter().all(|v| v.is_finite() && *v >= 0.),
            "XRD_DECOMPOSITION_NUMERIC: intensity overflow"
        );
        let residual: Vec<_> = (0..self.x.len())
            .map(|i| {
                (self.target[i]
                    - columns
                        .iter()
                        .zip(&inner.areas)
                        .map(|(c, a)| c[i] * a)
                        .sum::<f64>())
                    * self.weights[i].sqrt()
            })
            .collect();
        ensure!(
            residual.iter().all(|v| v.is_finite())
                && residual.iter().map(|v| v * v).sum::<f64>().is_finite(),
            "XRD_DECOMPOSITION_NUMERIC: residual overflow"
        );
        Ok(Evaluation {
            columns,
            inner,
            residual,
        })
    }
}
fn diagnostics(
    columns: &[Vec<f64>],
    weights: &[f64],
    groups: &[Group],
) -> Result<(usize, Option<f64>, Vec<Correlation>)> {
    diagnostics_by_id(columns, weights, |j| &groups[j].id)
}

fn diagnostics_by_id<'a>(
    columns: &[Vec<f64>],
    weights: &[f64],
    id: impl Fn(usize) -> &'a str,
) -> Result<(usize, Option<f64>, Vec<Correlation>)> {
    // QR with two-pass reorthogonalization, then small SVD. Normalize columns
    // to separate geometrical identifiability from arbitrary intensity units.
    let n = columns.len();
    let mut r = DMatrix::zeros(n, n);
    let mut basis: Vec<Vec<f64>> = Vec::new();
    let mut normalized = Vec::new();
    for (j, c) in columns.iter().enumerate() {
        let mut v: Vec<_> = c.iter().zip(weights).map(|(c, w)| c * w.sqrt()).collect();
        let norm = v.iter().map(|v| v * v).sum::<f64>().sqrt();
        ensure!(
            norm.is_finite(),
            "XRD_DECOMPOSITION_NUMERIC: design overflow"
        );
        if norm > 0. {
            for v in &mut v {
                *v /= norm;
            }
        }
        normalized.push(v.clone());
        for _ in 0..2 {
            for (i, q) in basis.iter().enumerate() {
                let dot = v.iter().zip(q).map(|(a, b)| a * b).sum::<f64>();
                r[(i, j)] += dot;
                for (v, q) in v.iter_mut().zip(q) {
                    *v -= dot * q;
                }
            }
        }
        let norm = v.iter().map(|v| v * v).sum::<f64>().sqrt();
        if norm > 1e-12 {
            r[(basis.len(), j)] = norm;
            basis.push(v.into_iter().map(|v| v / norm).collect());
        }
    }
    let svd = nalgebra::linalg::SVD::try_new(r, false, false, 1e-15, 2000)
        .context("XRD_DECOMPOSITION_RANK: SVD did not converge")?;
    let largest = svd.singular_values.iter().copied().fold(0., f64::max);
    let rank = svd
        .singular_values
        .iter()
        .filter(|&&v| v > largest * 1e-9 && v > 0.)
        .count();
    let condition = if rank == n && n > 0 {
        let smallest = svd
            .singular_values
            .iter()
            .copied()
            .fold(f64::INFINITY, f64::min);
        Some((largest / smallest).max(1.))
    } else {
        None
    };
    let mut correlations = Vec::new();
    for i in 0..n {
        for j in 0..i {
            let value = normalized[i]
                .iter()
                .zip(&normalized[j])
                .map(|(a, b)| a * b)
                .sum::<f64>()
                .clamp(-1., 1.);
            if value.abs() >= 0.95 {
                correlations.push(Correlation {
                    first: id(j).to_owned(),
                    second: id(i).to_owned(),
                    value,
                });
            }
        }
    }
    Ok((rank, condition, correlations))
}

pub fn calculate(r: FitRequest, mut progress: impl FnMut(&str)) -> Result<FitResult> {
    let started = Instant::now();
    let s = &r.settings;
    let recipe = s.decomposition.as_ref().unwrap();
    let waves = spectrum(s)?;
    let shortest = waves.iter().map(|&(w, _)| w).fold(f64::INFINITY, f64::min);
    progress("phases");
    let phases = r
        .phases
        .iter()
        .map(|p| read_phase(p, s, shortest))
        .collect::<Result<Vec<_>>>()?;
    let groups = groups(&phases)?;
    let selected: Vec<_> =
        r.x.iter()
            .enumerate()
            .filter(|(_, x)| **x >= s.min_angle && **x <= s.max_angle)
            .map(|(i, _)| i)
            .collect();
    let large_pawley = recipe.solver == Some(Solver::LargeFixedV1);
    let large_le_bail = recipe.solver == Some(Solver::LargeFixedLeBailV1);
    let large = large_pawley || large_le_bail;
    if large_pawley {
        long_pawley::bounds(selected.len(), groups.len()).map_err(|why| {
            anyhow::anyhow!(
                "XRD_DECOMPOSITION_LONG_LIMIT: {why}; N={}; G={}; N*G={}",
                selected.len(),
                groups.len(),
                selected.len().saturating_mul(groups.len())
            )
        })?;
    } else if large_le_bail {
        require_long_sharing_budget(selected.len(), groups.len())?;
    } else {
        require_dense_budget(selected.len(), groups.len())?;
    }
    let x: Vec<_> = selected.iter().map(|&i| r.x[i]).collect();
    let y: Vec<_> = selected.iter().map(|&i| r.y[i]).collect();
    let mut weights: Vec<_> = selected
        .iter()
        .map(|&i| {
            r.weights
                .as_ref()
                .map_or_else(|| 1. / r.y[i].max(1.), |w| w[i])
        })
        .collect();
    crate::exclusions::apply_weights(&x, &mut weights, &s.excluded_ranges)?;
    ensure!(
        y.iter().zip(&weights).any(|(y, w)| y * w > 0.),
        "XRD_DECOMPOSITION_SIGNAL: no positive included counts"
    );
    let supports = if let Some(a) = &s.anchors {
        a.anchors.clone()
    } else {
        background::estimate_anchors(&x, &y, &weights, None)?
    };
    let background = background::initial_curve(&x, &supports, s.background_step)?;
    let target: Vec<_> = y.iter().zip(&background).map(|(y, b)| y - b).collect();
    let dx: Vec<_> = (0..x.len())
        .map(|i| {
            if i == 0 {
                (x[1] - x[0]) / 2.
            } else if i + 1 == x.len() {
                (x[i] - x[i - 1]) / 2.
            } else {
                (x[i + 1] - x[i - 1]) / 2.
            }
        })
        .collect();
    let parameters = geometry_parameters(&phases, s);
    let problem = Problem {
        groups: &groups,
        waves: &waves,
        phases: &phases,
        settings: s,
        x: &x,
        target: &target,
        weights: &weights,
        dx: &dx,
    };
    progress("fit");
    use crate::least_squares::StopReason;
    let (geometry_values, outer_stop, outer_iterations, outer_evaluations, evaluated, certificate) =
        if large {
            // Fixed geometry evaluates once. Preserve unweighted columns for full
            // residual/output, including points whose weight is zero.
            let fixed_values: Vec<_> = parameters.iter().map(|p| p.value).collect();
            let (cells, zero, g, l) = geometry(&phases, s, &fixed_values);
            let columns = columns(&problem, &cells, zero, g, l)?;
            let (inner, certificate) = if large_le_bail {
                let inner = le_bail_run(&columns, &target, &weights, &dx, true)?;
                let note = format!(
                    "Large fixed Le Bail: {} of {} sharing sweeps without geometry variation and without a dense Gram matrix. Reported allocation is not certified unique.",
                    inner.iterations, INNER_LIMIT
                );
                (inner, note)
            } else {
                let sqrt_weights: Vec<_> = weights.iter().map(|w| w.sqrt()).collect();
                let weighted = |c: &[f64]| {
                    c.iter()
                        .zip(&sqrt_weights)
                        .map(|(v, w)| v * w)
                        .collect::<Vec<_>>()
                };
                let weighted_target = weighted(&target);
                let result = long_pawley::solve(
                    columns.iter().map(|c| weighted(c)).collect(),
                    &weighted_target,
                    || false,
                )
                .map_err(|why| anyhow::anyhow!("XRD_DECOMPOSITION_LONG_SOLVE: {why}"))?;
                let certificate = format!(
                    "Large fixed Pawley: {} full checks, {} restricted solves, maximum {} simultaneously active groups, {} direct fallbacks, {} cached pairs and {} work units; relative KKT {:.3e} (limit 1e-8).",
                    result.passes,
                    result.solves,
                    result.active_max,
                    result.fallbacks,
                    result.cached_pairs,
                    result.work,
                    result.relative_kkt
                );
                (
                    Inner {
                        areas: result.areas,
                        iterations: result.solves,
                        converged: true,
                        last_sharing_step: None,
                    },
                    certificate,
                )
            };
            (
                fixed_values,
                StopReason::Fixed,
                0,
                0,
                Evaluation {
                    columns,
                    inner,
                    residual: Vec::new(),
                },
                Some(certificate),
            )
        } else {
            let outer = crate::least_squares::minimize(
                &parameters,
                |v| Ok(problem.evaluate(v)?.residual),
                crate::least_squares::SolverOptions {
                    max_iterations: 60,
                    ..Default::default()
                },
            )?;
            let evaluated = problem.evaluate(&outer.values)?;
            (
                outer.values,
                outer.stop,
                outer.iterations,
                outer.evaluations,
                evaluated,
                None,
            )
        };
    let (cells, zero, g, l) = geometry(&phases, s, &geometry_values);
    // Geometry can move enumerated candidates above the Bragg sphere. They have
    // zero design columns; they are not physical reflections at the final cell.
    let active: Vec<_> = groups
        .iter()
        .enumerate()
        .filter(|(_, gr)| first_angle(q2(cells[gr.phase], gr.hkls[0]).unwrap(), &waves).is_some())
        .map(|(i, _)| i)
        .collect();
    let sharing_overlap =
        large_le_bail.then(|| sharing_overlap::analyze(&evaluated.columns, &weights, &dx, &active));
    let (rank, condition, correlations) = if large {
        (None, None, None)
    } else {
        let reported_groups: Vec<_> = active
            .iter()
            .map(|&j| Group {
                phase: groups[j].phase,
                id: groups[j].id.clone(),
                hkls: groups[j].hkls.clone(),
            })
            .collect();
        let reported_columns: Vec<_> = active
            .iter()
            .map(|&j| evaluated.columns[j].clone())
            .collect();
        let (rank, condition, correlations) =
            diagnostics(&reported_columns, &weights, &reported_groups)?;
        (Some(rank), condition, Some(correlations))
    };
    let mut contributions: Vec<_> = phases
        .iter()
        .map(|p| PhaseCurve {
            phase_id: p.id.clone(),
            name: p.name.clone(),
            values: vec![0.; x.len()],
        })
        .collect();
    for (j, group) in groups.iter().enumerate() {
        for (value, c) in contributions[group.phase]
            .values
            .iter_mut()
            .zip(&evaluated.columns[j])
        {
            *value += c * evaluated.inner.areas[j];
        }
    }
    let calculated: Vec<_> = (0..x.len())
        .map(|i| background[i] + contributions.iter().map(|p| p.values[i]).sum::<f64>())
        .collect();
    let residual: Vec<_> = y.iter().zip(&calculated).map(|(a, b)| a - b).collect();
    let numerator = residual
        .iter()
        .zip(&weights)
        .map(|(v, w)| v * v * w)
        .sum::<f64>();
    let denominator = y.iter().zip(&weights).map(|(v, w)| v * v * w).sum::<f64>();
    let rwp = 100. * (numerator / denominator).sqrt();
    ensure!(
        rwp.is_finite() && calculated.iter().all(|v| v.is_finite()),
        "XRD_DECOMPOSITION_NUMERIC: result overflow"
    );
    let exact_residual = numerator <= 1e-18 * denominator;
    let stop = if evaluated.inner.converged && exact_residual {
        "converged"
    } else if !evaluated.inner.converged || outer_stop == StopReason::IterationLimit {
        "iteration-limit"
    } else if outer_stop == StopReason::Stalled {
        "stalled"
    } else {
        "converged"
    };
    let mut notes=vec![
        "Background independently estimated or supplied as reviewed supports, then fixed during all geometry/intensity cycles; its uncertainty is not propagated.".into(),
        "Nonnegative free integrated profile areas; no phase mass fractions, structure factors or Scherrer sizes. No instrument-standard validation available.".into(),
        "Each hkl listed is one symmetry/Friedel-family representative. Same-phase exact coincident families are combined only if active cell coordinates cannot split them; cross-phase coincident identities remain separate.".into(),
        "Reflection universe: complete symmetry-allowed families in a conservative search-cell envelope up to max_angle+10deg+zero_range (capped 178deg); no atomic or relative-intensity pruning. Profile tails evaluated on all observations without kernel truncation; tails of centres outside this declared window are omitted.".into(),
        "Intensities use infinite-line unit-area Voigt profiles; Bragg-accessible radiation component fractions are renormalized to sum to one for each reflection. Reported angle is primary component, or first accessible active component if primary is beyond the Bragg sphere.".into(),
    ];

    if large && let Some(bound) = background::fixed_floor(&x, &y, &background, &weights) {
        notes.push(format!(
            "Fixed-background Rwp lower bound: {:.6}%. The background exceeds some included observations; no nonnegative peaks can reduce this part of the residual.",
            bound.rwp_pct
        ));
        if bound.first_degree_included >= 8
            && bound.first_degree_exceeded == bound.first_degree_included
        {
            notes.push(format!(
                "Check the low-angle background: it is above all {} included observations in the first degree of this fit.",
                bound.first_degree_included
            ));
        }
    }
    if let Some(certificate) = certificate {
        notes.push(certificate);
        notes.push("Intensity rank, condition, correlations and sigma not evaluated in large fixed mode. Small profile residual or certified optimality does not establish uniquely recovered reflection intensities.".into());
    } else {
        notes.extend([
        "Intensity rank/condition use normalized weighted design columns (relative singular-value threshold 1e-9); correlations are column cosines >=0.95, not covariance estimates. All sigma are null: boundary, background and geometry uncertainty not propagated.".into(),
        format!("Outer geometry stop {:?}; {} iterations, {} evaluations; final intensity solver {} iterations ({stop}). Fixed geometry still solves free intensities.",outer_stop,outer_iterations,outer_evaluations,evaluated.inner.iterations),
        "A numerically exact weighted profile residual (norm <=1e-9 of observed norm), together with inner intensity convergence, is also accepted as convergence even if the bounded geometry solver stalls at machine precision.".into(),
        "Cell edges are bounded by initial*(1 +/- cell_range); independent angles by +/- min(180*cell_range,7) degrees. Zero by +/- zero_range; refined width sum 0.045..7deg and Gaussian fraction 0..1. This is a local bounded geometry search, not a global indexing proof.".into(),
        ]);
    }
    if s.radiation_lines.is_some() {
        notes.push(format!(
            "Fixed discrete spectrum ({} lines): no per-line source FWHM is modeled. This approximation does not establish Rigaku profile equivalence.",
            waves.len()
        ));
    }
    match recipe.method {
        Method::Pawley if large => {},
        Method::Pawley=>notes.push("Pawley intensities solve weighted nonnegative least squares by scaled cyclic coordinate minimization, with a bounded active-set polish if needed; convergence checked with KKT residual (1e-8 relative). Rank-deficient allocations are nonunique.".into()),
        Method::LeBail=>{
            notes.push("Le Bail starts every group at the same positive area; cyclic Rietveld intensity sharing uses w_i*trapezoid_dx_i partition weights and normalizes by each column's included weighted support. This is a weighted sharing convention, not a least-squares intensity solve; geometry uses weighted SSE. Exact overlaps preserve equal starts; near overlaps remain initialization sensitive.".into());
            let negatives=target.iter().zip(&weights).filter(|(v,w)|**v<0. && **w>0.).count();
            notes.push(format!("Le Bail clips negative background-subtracted signal to zero for partitioning ({negatives} included observations); original signed residual is retained for Rwp."));
            if large_le_bail {
                notes.push(sharing_gap::note(
                    &evaluated.columns,
                    &evaluated.inner.areas,
                    &target,
                    &weights,
                    &dx,
                ));
            }
            if let Some(overlap) = &sharing_overlap {
                let exact=overlap.exact_groups.iter().filter(|&&v|v).count();
                notes.push(format!("Fixed sharing exact overlaps: {exact} supported groups have identical profiles on included rows; {} groups have no included support. Zero exact overlaps does not establish separability.",overlap.unsupported_count));
                notes.push(sharing_overlap::terminal_note(evaluated.inner.last_sharing_step,TOLERANCE));
            }
            if let Some((intensity, profile)) = evaluated.inner.last_sharing_step {
                if profile.is_finite() {
                    notes.push(format!("Last sharing step: maximum scaled area change {intensity:.3e} (threshold {TOLERANCE:.1e}); relative weighted profile change {profile:.3e}. A stable summed profile does not certify individual reflection intensities."));
                } else {
                    notes.push(format!("Last sharing step: maximum scaled area change {intensity:.3e} (threshold {TOLERANCE:.1e}); relative weighted profile change undefined."));
                }
            }
        }
    }
    if rank.is_some_and(|rank| rank < active.len())
        || correlations.as_ref().is_some_and(|c| !c.is_empty())
    {
        notes.push("Overlap ambiguity: low profile residual does not establish uniquely recovered reflection intensities; inspect rank, correlations and inseparable families.".into());
    }
    if stop != "converged" {
        notes.push("Convergence was not established; result is the last bounded iterate and requires review.".into());
    }
    let report = Report {
        method: recipe.method,
        intensity_constraint: "nonnegative",
        stop,
        iterations: outer_iterations + evaluated.inner.iterations,
        evaluations: outer_evaluations + 1,
        phases: phases
            .iter()
            .enumerate()
            .map(|(i, p)| PhaseReport {
                id: p.id.clone(),
                name: p.name.clone(),
                space_group: p.space_group.clone(),
                cell: cells[i],
                diagnostics: p.diagnostics.clone(),
            })
            .collect(),
        groups: active
            .iter()
            .map(|&j| {
                let group = &groups[j];
                let q = q2(cells[group.phase], group.hkls[0]).unwrap();
                GroupReport {
                    id: group.id.clone(),
                    phase_id: phases[group.phase].id.clone(),
                    hkls: group.hkls.clone(),
                    two_theta_deg: first_angle(q, &waves).unwrap() + zero,
                    integrated_intensity: evaluated.inner.areas[j],
                    sigma: None,
                    inseparable: group.hkls.len() > 1
                        || sharing_overlap.as_ref().is_some_and(|o| o.exact_groups[j]),
                }
            })
            .collect(),
        intensity_rank: rank,
        intensity_condition: condition,
        correlations,
        gaussian_fwhm_deg: g,
        lorentzian_fwhm_deg: l,
        notes: notes.clone(),
    };
    let exclusions = (!s.excluded_ranges.is_empty()).then(|| crate::exclusions::ExclusionSummary {
        ranges: s.excluded_ranges.clone(),
        included_count: weights.iter().filter(|&&w| w > 0.).count(),
        excluded_count: weights.iter().filter(|&&w| w == 0.).count(),
    });
    Ok(FitResult {
        engine_version: if large_le_bail {
            "apio-xrd-10"
        } else if large_pawley {
            "apio-xrd-9"
        } else if recipe.method == Method::Pawley {
            "apio-xrd-7"
        } else {
            "apio-xrd-8"
        },
        x,
        observed: y,
        calculated,
        background,
        residual,
        weights,
        contributions,
        phases: vec![],
        rwp_pct: rwp,
        zero_shift_deg: zero,
        notes,
        composition_sensitive: false,
        background_diagnostics: None,
        elapsed_ms: started.elapsed().as_secs_f64() * 1000.,
        wpd: None,
        refinement: None,
        exclusions,
        decomposition: Some(report),
    })
}

#[cfg(test)]
mod numerical_tests {
    use super::*;
    #[test]
    fn preflight_preserves_dense_limits_and_explains_all_three_budgets() {
        let ni = require_dense_budget(5275, 887).unwrap_err().to_string();
        assert!(ni.starts_with("XRD_DECOMPOSITION_GROUP_LIMIT:"));
        assert!(ni.contains("G=887/256"));
        assert!(ni.contains("N*G=4678925/4000000"));
        assert!(ni.contains("N*G^2=4150206475/120000000"));
        assert!(require_dense_budget(2572, 216).is_ok());
        let next = require_dense_budget(2573, 216).unwrap_err().to_string();
        assert!(next.starts_with("XRD_DECOMPOSITION_MATRIX_LIMIT:"));
        assert!(next.contains("N*G^2=120045888/120000000"));
    }
    #[test]
    fn ordered_index_preserves_first_representative_and_chain_boundaries() {
        for values in [
            vec![1.0, 1.0 + 1.5e-11, 1.0 + 0.8e-11, 1.0 + 2.4e-11, 1.0],
            vec![1e-14, 1e-14 + 1.6e-23, 1e-14 + 0.9e-23],
            (0..4096)
                .map(|i| 0.003 + f64::from((i * 1777) % 4919) / 1600.)
                .collect(),
            (0..600)
                .map(|i| 2. + f64::from((i * 337) % 499) * 0.3e-11)
                .collect(),
        ] {
            let mut first_seen: Vec<f64> = Vec::new();
            let mut index = BTreeMap::new();
            for a in values {
                let legacy = first_seen
                    .iter()
                    .position(|&b| (a - b).abs() <= 1e-11 * a.max(b).max(1e-12));
                assert_eq!(matching_group(&index, a), legacy);
                if legacy.is_none() {
                    index.insert(a.to_bits(), first_seen.len());
                    first_seen.push(a);
                }
            }
        }
    }

    #[test]
    fn large_fixed_le_bail_budget_accepts_complete_cases_and_fails_before_fit() {
        assert!(require_long_sharing_budget(5275, 887).is_ok());
        assert!(require_long_sharing_budget(5275, 959).is_ok());
        assert!(require_long_sharing_budget(5200, 1000).is_ok());
        let err = require_long_sharing_budget(5201, 1000)
            .unwrap_err()
            .to_string();
        assert!(err.contains("N*G*5000=26005000000/26000000000"));
        assert!(require_long_sharing_budget(100, 1025).is_err());
        assert!(require_long_sharing_budget(50001, 1).is_err());
        assert!(require_long_sharing_budget(usize::MAX, usize::MAX).is_err());
    }

    #[test]
    fn large_fixed_le_bail_checks_numeric_risk_and_reports_stagnation() {
        let c = vec![vec![1., 0.001, 0.0005], vec![1., 0.0005, 0.001]];
        let fit = le_bail_run(&c, &[2., 0.00175, 0.00125], &[1.; 3], &[1.; 3], true).unwrap();
        assert!(!fit.converged && fit.iterations == INNER_LIMIT);
        let (area, profile) = fit.last_sharing_step.unwrap();
        assert!(area > TOLERANCE && profile < area / 100.);
        assert!(le_bail_run(&c, &[f64::MAX; 3], &[1.; 3], &[1.; 3], true).is_err());
    }

    #[test]
    fn le_bail_contiguous_sweep_matches_legacy_expression_bitwise() {
        let c = vec![
            vec![1., 0.1, 0.3, 1., 0.],
            vec![1., 0.1, 0.3, 1., 0.],
            vec![0., 0., 1e-14, 2e-14, 0.],
            vec![0.; 5],
        ];
        let t: [f64; 5] = [5., -4., 1., 25., 50.];
        let w = [2., 0.5, 0.7, 0., 1.];
        let dx = [0.1, 0.4, 0.6, 0.3, 0.2];
        let rows = SharingRows {
            measure: w.iter().zip(dx).map(|(w, d)| w * d).collect(),
            positive: t.iter().map(|y| y.max(0.)).collect(),
        };

        let sums: Vec<_> = c
            .iter()
            .map(|col| (0..5).map(|i| col[i] * w[i] * dx[i]).sum::<f64>())
            .collect();
        let mut a = vec![2.; c.len()];
        let mut calculated = vec![123_f64; t.len()];
        let mut next = vec![f64::NAN; c.len()];
        for _ in 0..13 {
            let old: Vec<_> = (0..5)
                .map(|i| c.iter().zip(&a).map(|(col, a)| col[i] * a).sum::<f64>())
                .collect();
            let expected: Vec<_> = c
                .iter()
                .enumerate()
                .map(|(j, col)| {
                    if sums[j] <= 0. {
                        return 0.;
                    }
                    a[j] * (0..5)
                        .map(|i| {
                            if old[i] > 0. {
                                w[i] * dx[i] * col[i] * t[i].max(0.) / old[i]
                            } else {
                                0.
                            }
                        })
                        .sum::<f64>()
                        / sums[j]
                })
                .collect();
            sharing_sweep(&c, &a, &sums, &rows, &mut calculated, &mut next, false);
            assert!(
                calculated
                    .iter()
                    .zip(old)
                    .all(|(l, r)| l.to_bits() == r.to_bits())
            );
            assert!(
                next.iter()
                    .zip(expected)
                    .all(|(l, r)| l.to_bits() == r.to_bits())
            );
            assert_eq!(next[0], next[1]);
            std::mem::swap(&mut a, &mut next);
        }
    }

    #[test]
    fn exact_underflow_sweep_preserves_curve_and_sharing_update() {
        let c = vec![
            vec![1., 0., 0., 2., 0.],
            vec![1., 0.5, 1.5, 0.5, -0.],
            vec![1., 0.25, 0.25, 1., 0.],
            vec![0., 0., 0., 1., 0.],
        ];
        let a = [2., f64::from_bits(3), f64::from_bits((1 << 52) - 1), 0.];
        let sums = [3., 3.5, 2.5, 1.];
        let rows = SharingRows {
            measure: vec![1.; 5],
            positive: vec![1., f64::from_bits(7), 0., 3., 0.],
        };
        let mut baseline_curve = [0.; 5];
        let mut new_curve = [0.; 5];
        let mut baseline_update = [0.; 4];
        let mut new_update = [0.; 4];
        sharing_sweep(
            &c,
            &a,
            &sums,
            &rows,
            &mut baseline_curve,
            &mut baseline_update,
            false,
        );
        sharing_sweep(&c, &a, &sums, &rows, &mut new_curve, &mut new_update, true);
        assert!(baseline_curve[1].is_subnormal());
        assert_eq!(
            baseline_curve.map(f64::to_bits),
            new_curve.map(f64::to_bits)
        );
        assert_eq!(
            baseline_update.map(f64::to_bits),
            new_update.map(f64::to_bits)
        );
    }

    #[test]
    fn le_bail_can_stabilize_profile_without_certifying_areas() {
        let c = vec![vec![1., 0.001, 0.0005], vec![1., 0.0005, 0.001]];
        let fit = le_bail(&c, &[2., 0.00175, 0.00125], &[1.; 3], &[1.; 3]);
        assert!(!fit.converged);
        let (intensity_step, profile_step) = fit.last_sharing_step.unwrap();
        assert!(intensity_step > TOLERANCE, "{intensity_step}");
        assert!(
            profile_step < intensity_step / 100.,
            "{profile_step} {intensity_step}"
        );
    }
    #[test]
    fn le_bail_does_not_stop_early_when_a_tail_has_a_large_area() {
        let c = vec![vec![1., 1., 0.], vec![1., 0., 0.], vec![0., 0., 1e-14]];
        let fit = le_bail(&c, &[3., 1., 1.], &[1.; 3], &[1.; 3]);
        assert!(
            fit.converged && (fit.areas[0] - 1.).abs() < 1e-6 && (fit.areas[1] - 2.).abs() < 1e-6,
            "{:?}",
            fit.areas
        );
    }
    #[test]
    fn pawley_certifies_nearly_parallel_peaks_without_relaxing_kkt() {
        let c = vec![
            vec![1., 0.001, 0.],
            vec![1., 0., 0.001],
            vec![1., 0.001, 0.],
        ];
        let fit = pawley(&c, &[2., 0.001, 0.001], &[1.; 3]);
        assert!(
            fit.converged,
            "iterations={}, areas={:?}",
            fit.iterations, fit.areas
        );
        // The duplicate's allocation is not identifiable; the summed curve is.
        assert!((fit.areas[0] + fit.areas[2] - 1.).abs() < 1e-6);
        assert!((fit.areas[1] - 1.).abs() < 1e-6);
    }

    #[test]
    fn pawley_is_invariant_to_common_small_weight_scale() {
        let c = vec![vec![1., 1.], vec![1., 0.]];
        let fit = pawley(&c, &[3., 1.], &[1e-20; 2]);
        assert!(
            fit.converged && (fit.areas[0] - 1.).abs() < 1e-6 && (fit.areas[1] - 2.).abs() < 1e-6,
            "{:?}",
            fit.areas
        );
    }
    #[test]
    fn weighted_nnls_has_analytic_boundary_solution_while_sharing_is_distinct() {
        // min (a+b-1)^2 + 4*(b-3)^2, a,b>=0: a=0, b=13/5.
        let c = vec![vec![1., 0.], vec![1., 1.]];
        let fit = pawley(&c, &[1., 3.], &[1., 4.]);
        assert!(fit.converged && fit.areas[0].abs() < 1e-8 && (fit.areas[1] - 2.6).abs() < 1e-7);
        let share = le_bail(&c, &[1., 3.], &[1., 4.], &[1., 1.]);
        // Weighted Rietveld-sharing fixed point for b alone is (1+4*3)/(1+4).
        assert!((share.areas[1] - 2.6).abs() < 1e-6);
        // Fully coincident columns preserve equal arbitrary starts, no invented separation.
        let overlap = le_bail(
            &[vec![1., 2.], vec![1., 2.]],
            &[6., 12.],
            &[1., 1.],
            &[1., 1.],
        );
        assert!((overlap.areas[0] - 3.).abs() < 1e-9 && (overlap.areas[1] - 3.).abs() < 1e-9);
    }
}

#[cfg(test)]
mod exact_underflow_test {
    use super::positive_subnormal_product;

    #[test]
    fn exact_underflow_matches_native_rounding() {
        let mask = (1_u64 << 52) - 1;
        let areas = [1, 2, 3, 5, 0x7ff, mask - 1, mask];
        let points = [
            0.0,
            -0.0,
            f64::from_bits(1),
            f64::MIN_POSITIVE,
            0.25,
            0.5_f64.next_down(),
            0.5,
            0.5_f64.next_up(),
            1.0,
            1.0_f64.next_up(),
            1.5,
            2.0,
            31.0,
            f64::MAX,
            -0.5,
            f64::INFINITY,
        ];
        for a in areas {
            for p in points {
                let expected = std::hint::black_box(f64::from_bits(a)) * std::hint::black_box(p);
                assert_eq!(
                    positive_subnormal_product(p, a).to_bits(),
                    expected.to_bits(),
                    "{a:x} {p}"
                );
            }
        }
        let mut state = 0x6a09e667f3bcc909_u64;
        let mut next = || {
            state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
            state ^ state.rotate_left(21)
        };
        for i in 0..250_000 {
            let a = (next() & mask).max(1);
            let exponent = if i % 2 == 0 {
                next() % 2047
            } else {
                970 + next() % 150
            };
            let p = f64::from_bits((exponent << 52) | (next() & mask));
            let expected = std::hint::black_box(f64::from_bits(a)) * std::hint::black_box(p);
            assert_eq!(
                positive_subnormal_product(p, a).to_bits(),
                expected.to_bits(),
                "{a:x} {p:e}"
            );
        }
    }
}

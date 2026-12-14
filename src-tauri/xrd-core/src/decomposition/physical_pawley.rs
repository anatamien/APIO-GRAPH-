//! Experimental fixed-geometry Pawley intensities for **physical** split
//! pseudo-Voigt profiles. This API takes a complete, explicitly supplied list
//! of powder groups, not a CIF, an archived curve or archived intensities.
//! There is no reflection discovery, inferred spectrum, refinement of shape,
//! background estimation, phase quantification or uncertainty propagation.

use super::{Correlation, diagnostics_by_id, long_pawley, require_dense_budget};
use crate::{profile::MIN_SPECIMEN_WIDTH_DEG, split_pseudo_voigt::SplitPseudoVoigt};
use anyhow::{Result, ensure};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;

mod joint_gain;
mod large_profile;

pub use joint_gain::JointHoldoutGain;
pub use large_profile::{LargeProfileReport, fit_large_profile_v1};

pub const METHOD: &str = "fixed-physical-split-pv-pawley-v1";
const NUMERIC: &str = "XRD_PAWLEY_EQ17_NUMERIC";
const SUPPORT: &str = "XRD_PAWLEY_EQ17_SUPPORT";
const LINE: &str = "XRD_PAWLEY_EQ17_LINE";
const KKT: f64 = 1e-8;

/// One explicit component of a group. All angles are degrees of 2θ.
#[derive(Clone, Copy, Debug, serde::Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub struct Line {
    /// Final center, including any independently selected zero correction.
    #[serde(
        deserialize_with = "crate::physical_pawley_wire::strict_float",
        serialize_with = "crate::wire::write_float"
    )]
    pub center_deg: f64,
    /// Entire FWHM of this line, not a Gaussian/Lorentzian component width.
    #[serde(
        deserialize_with = "crate::physical_pawley_wire::strict_float",
        serialize_with = "crate::wire::write_float"
    )]
    pub fwhm_deg: f64,
    /// Low-angle / high-angle half-width (not the legacy split Voigt ratio).
    #[serde(
        deserialize_with = "crate::physical_pawley_wire::strict_float",
        serialize_with = "crate::wire::write_float"
    )]
    pub asymmetry: f64,
    #[serde(
        deserialize_with = "crate::physical_pawley_wire::strict_float",
        serialize_with = "crate::wire::write_float"
    )]
    pub eta_low: f64,
    #[serde(
        deserialize_with = "crate::physical_pawley_wire::strict_float",
        serialize_with = "crate::wire::write_float"
    )]
    pub eta_high: f64,
    /// Fixed positive fraction of the group's integrated area on the real line.
    #[serde(
        deserialize_with = "crate::physical_pawley_wire::strict_float",
        serialize_with = "crate::wire::write_float"
    )]
    pub fraction: f64,
}

#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub struct Group {
    pub id: String,
    /// 1..5 distinct centers; positive fractions must already sum to one.
    pub lines: Vec<Line>,
}

#[derive(Clone, Copy)]
pub struct Request<'a> {
    /// Strictly increasing observation grid in [0, 180) degrees.
    pub x_deg: &'a [f64],
    /// Original nonnegative observations, not a profile minus its background.
    pub intensity: &'a [f64],
    /// Absolute pointwise standard deviations, not variances or weights.
    pub sigma: &'a [f64],
    /// Known independently of this solve. Never adjusted or clipped to y.
    pub fixed_background: &'a [f64],
    /// Same length as x. True = evaluate only; use all false for no holdout.
    pub held_out: &'a [bool],
    pub groups: &'a [Group],
}

#[derive(Debug, serde::Serialize)]
pub struct GroupArea {
    pub id: String,
    pub centers_deg: Vec<f64>,
    /// Nonnegative integrated intensity, not a height or mass fraction.
    pub area: f64,
    /// Whitened design support on training points, independent of fitted area.
    pub training_support: TrainingSupport,
}

/// A post-fit diagnostic of one group column, not a precision estimate.
/// Even a well supported group may be inseparable from a neighboring peak;
/// check the joint training rank, condition and correlations separately.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum TrainingSupport {
    /// ||c_train / sigma_train||₂ / ||c / sigma||₂ for the full group profile c,
    /// not a sum of per-line norms. In (0, 1]; 1 with no holdout, or when
    /// the held contribution is zero or negligible at floating-point precision.
    Ratio(f64),
    /// The positive ratio cannot be resolved as a normal f64. The fit is
    /// unaffected; this is not a zero-intensity or missing-group marker.
    Unrepresentable,
}

#[derive(Debug, serde::Serialize)]
pub struct Metrics {
    pub points: usize,
    /// ||residual / sigma||₂ / sqrt(points), not reduced chi-squared.
    pub rms_sigma: f64,
    /// 100 ||residual / sigma||₂ / ||intensity / sigma||₂, undefined for zero norm.
    pub rwp_pct: Option<f64>,
}

#[derive(Debug, serde::Serialize)]
pub struct Report {
    pub method: &'static str,
    /// Numeric request identity including the partition and group ids.
    pub request_sha256: String,
    /// In input order, including all NNLS boundary solutions.
    pub groups: Vec<GroupArea>,
    /// Peaks alone, on every original x including held-out observations.
    pub projected: Vec<f64>,
    /// Fixed background plus projected peaks.
    pub fitted: Vec<f64>,
    /// Original intensity minus fitted.
    pub residual: Vec<f64>,
    pub train: Metrics,
    pub held_out: Option<Metrics>,
    pub intensity_rank: usize,
    /// Condition of the weighted training design after column normalization.
    pub intensity_condition: f64,
    /// Pairs with training column cosine >=0.95, not a covariance estimate.
    pub correlations: Vec<Correlation>,
    /// Worst normalized gradient violation across the internal solution
    /// and the emitted training residual, relative to the scaled RHS.
    pub relative_kkt: f64,
    pub solves: usize,
}

fn validate(q: &Request<'_>) -> Result<Vec<usize>> {
    validate_with_dense_gate(q, true)
}

fn validate_with_dense_gate(q: &Request<'_>, dense: bool) -> Result<Vec<usize>> {
    let (n, g) = (q.x_deg.len(), q.groups.len());
    long_pawley::bounds(n, g).map_err(|why| anyhow::anyhow!("XRD_PAWLEY_EQ17_LIMIT: {why}"))?;
    if dense {
        require_dense_budget(n, g)?;
    }
    ensure!(
        [
            q.intensity.len(),
            q.sigma.len(),
            q.fixed_background.len(),
            q.held_out.len()
        ]
        .into_iter()
        .all(|len| len == n)
            && q.x_deg.iter().all(|x| (0. ..180.).contains(x))
            && q.x_deg.windows(2).all(|p| p[0] < p[1])
            && q.intensity
                .iter()
                .chain(q.fixed_background)
                .all(|v| v.is_finite() && *v >= 0.)
            && q.sigma.iter().all(|s| s.is_finite() && *s > 0.),
        "XRD_PAWLEY_EQ17_INPUT"
    );
    let train: Vec<_> = (0..n).filter(|&i| !q.held_out[i]).collect();
    ensure!(
        train.len() >= 40 && train.len() >= g && train.iter().any(|&i| q.intensity[i] > 0.),
        "XRD_PAWLEY_EQ17_TRAIN"
    );
    let mut ids = BTreeSet::new();
    for group in q.groups {
        ensure!(
            (1..=128).contains(&group.id.len())
                && group.id.trim() == group.id
                && !group.id.chars().any(char::is_control)
                && ids.insert(&group.id),
            "XRD_PAWLEY_EQ17_GROUP"
        );
        ensure!((1..=5).contains(&group.lines.len()), LINE);
        let mut sum = 0.;
        for (j, line) in group.lines.iter().enumerate() {
            ensure!(
                line.center_deg > 0.
                    && line.center_deg < 180.
                    && group.lines[..j]
                        .iter()
                        .all(|v| v.center_deg != line.center_deg)
                    && (MIN_SPECIMEN_WIDTH_DEG..=7.).contains(&line.fwhm_deg)
                    && (0.25..=4.).contains(&line.asymmetry)
                    && line.fraction > 0.
                    && line.fraction <= 1.,
                LINE
            );
            sum += line.fraction;
        }
        ensure!((sum - 1.).abs() <= 1e-12, LINE);
    }
    Ok(train)
}

fn column(group: &Group, grid: &[f64]) -> Result<Vec<f64>> {
    let mut values = vec![0.; grid.len()];
    for line in &group.lines {
        let kernel =
            SplitPseudoVoigt::new(line.fwhm_deg, line.asymmetry, line.eta_low, line.eta_high)?;
        let mut supported = false;
        for (value, &x) in values.iter_mut().zip(grid) {
            let contribution = line.fraction * kernel.density(x - line.center_deg)?;
            ensure!(contribution.is_finite() && contribution >= 0., NUMERIC);
            supported |= contribution > 0.;
            *value += contribution;
        }
        // Do not silently drop a line whose entire support underflowed.
        ensure!(supported, SUPPORT);
    }
    Ok(values)
}

fn whiten(value: f64, sigma: f64) -> Result<f64> {
    let z = value / sigma;
    ensure!(z.is_finite() && (value == 0. || z != 0.), NUMERIC);
    Ok(z)
}

// Unlike individual Gaussian tail samples in an otherwise supported
// design column, counts and residuals may *all* be subnormal after weighting.
// Accumulating such norms can spuriously make unequal values identical.
fn weighted_datum(value: f64, sigma: f64) -> Result<f64> {
    let z = whiten(value, sigma)?;
    ensure!(!z.is_subnormal(), NUMERIC);
    Ok(z)
}

fn weighted_column(q: &Request<'_>, train: &[usize], column: &[f64]) -> Result<(Vec<f64>, f64)> {
    let values = train
        .iter()
        .map(|&i| whiten(column[i], q.sigma[i]))
        .collect::<Result<Vec<_>>>()?;
    let norm2 = values.iter().map(|&x| x * x).sum::<f64>();
    ensure!(norm2.is_finite(), NUMERIC);
    ensure!(norm2.is_normal(), SUPPORT);
    Ok((values, norm2.sqrt()))
}

// The solver certifies scaled internal variables. Unscaling or adding a
// large fixed background can erase a peak. Recheck the *returned* residual
// on training rows only. A common amplitude factor cancels from the ratio
// and keeps tiny, nonzero right-hand sides from disappearing in dot products.
fn emitted_kkt(
    q: &Request<'_>,
    train: &[usize],
    target: &[f64],
    columns: &[Vec<f64>],
    areas: &[f64],
    residual: &[f64],
) -> Result<f64> {
    let errors = train
        .iter()
        .map(|&i| weighted_datum(residual[i], q.sigma[i]))
        .collect::<Result<Vec<_>>>()?;
    let amplitude = target
        .iter()
        .chain(&errors)
        .map(|v| v.abs())
        .fold(0., f64::max);
    if amplitude == 0. {
        return Ok(0.);
    }
    let (mut scale, mut violation) = (0_f64, 0_f64);
    for (column, &area) in columns.iter().zip(areas) {
        let (values, norm) = weighted_column(q, train, column)?;
        let (mut rhs, mut gradient) = (0., 0.);
        for ((value, &t), &e) in values.iter().zip(target).zip(&errors) {
            let unit = value / norm;
            rhs += unit * (t / amplitude);
            gradient += unit * (e / amplitude);
        }
        scale = scale.max(rhs.abs());
        violation = violation.max(if area > 0. { gradient.abs() } else { gradient });
    }
    if violation == 0. {
        return Ok(0.);
    }
    ensure!(scale > 0., "XRD_PAWLEY_EQ17_KKT");
    Ok(violation / scale)
}

fn metrics(q: &Request<'_>, residual: &[f64], held: bool) -> Result<Option<Metrics>> {
    let (mut points, mut signal, mut error) = (0, 0_f64, 0_f64);
    for (i, &r) in residual
        .iter()
        .enumerate()
        .filter(|(i, _)| q.held_out[*i] == held)
    {
        points += 1;
        signal = signal.hypot(weighted_datum(q.intensity[i], q.sigma[i])?);
        error = error.hypot(weighted_datum(r, q.sigma[i])?);
    }
    if points == 0 {
        return Ok(None);
    }
    let rms_sigma = error / (points as f64).sqrt();
    ensure!(
        signal.is_finite() && (rms_sigma.is_normal() || error == 0.),
        NUMERIC
    );
    let rwp_pct = if signal == 0. {
        None
    } else {
        let ratio = error / signal;
        ensure!(
            (ratio.is_normal() || error == 0.) && (100. * ratio).is_finite(),
            NUMERIC
        );
        Some(100. * ratio)
    };
    Ok(Some(Metrics {
        points,
        rms_sigma,
        rwp_pct,
    }))
}

fn support_norms(q: &Request<'_>, column: &[f64], rows: std::ops::Range<usize>) -> (f64, f64) {
    // Pairwise reduction: thousands of small terms can matter together
    // even if each would round away next to the strongest reflection.
    if rows.len() > 32 {
        let mid = rows.start + rows.len() / 2;
        let (ta, ha) = support_norms(q, column, rows.start..mid);
        let (tb, hb) = support_norms(q, column, mid..rows.end);
        return (ta.hypot(tb), ha.hypot(hb));
    }
    // c/sigma on a held point can overflow even with a normal final ratio.
    // Scale BOTH norms by 2^-96. Under the checked bounds c < 32 (unit
    // area, H >= 0.045), sigma >= 2^-1074 and sqrt(N) < 256, so even the
    // full norm stays below 2^991. The accepted training norm is >= 2^-511
    // before scaling. Multiply small sigma first to preserve tiny c.
    const SCALE: f64 = (1_u128 << 96) as f64;
    let (mut train, mut held) = (0_f64, 0_f64);
    for i in rows {
        let c = column[i];
        let sigma = q.sigma[i];
        let value = if sigma < 1. {
            c / (sigma * SCALE)
        } else {
            (c / sigma) / SCALE
        };
        let norm = if q.held_out[i] { &mut held } else { &mut train };
        *norm = norm.hypot(value);
    }
    (train, held)
}

fn training_support(q: &Request<'_>, column: &[f64]) -> TrainingSupport {
    let (train, held) = support_norms(q, column, 0..column.len());
    let ratio = train / train.hypot(held);
    if ratio.is_normal() {
        TrainingSupport::Ratio(ratio)
    } else {
        TrainingSupport::Unrepresentable
    }
}

// NUL-terminated method; counts and UTF-8 byte lengths are u64 LE. All f64
// fields hash their original LE bits, including the sign of a numeric zero.
fn identity(q: &Request<'_>) -> String {
    let mut hash = Sha256::new();
    hash.update(METHOD.as_bytes());
    hash.update([0]);
    hash.update((q.x_deg.len() as u64).to_le_bytes());
    hash.update((q.groups.len() as u64).to_le_bytes());
    for block in [q.x_deg, q.intensity, q.sigma, q.fixed_background] {
        for v in block {
            hash.update(v.to_le_bytes());
        }
    }
    for &hold in q.held_out {
        hash.update([u8::from(hold)]);
    }
    for g in q.groups {
        hash.update((g.id.len() as u64).to_le_bytes());
        hash.update(g.id.as_bytes());
        hash.update((g.lines.len() as u64).to_le_bytes());
        for v in &g.lines {
            for x in [
                v.center_deg,
                v.fwhm_deg,
                v.asymmetry,
                v.eta_low,
                v.eta_high,
                v.fraction,
            ] {
                hash.update(x.to_le_bytes());
            }
        }
    }
    format!("{:x}", hash.finalize())
}

/// Fit only the free group areas by weighted NNLS, with physical Eq. 17
/// densities at every supplied x. No tail cutoff or grid renormalization.
/// All centers must lie in (0,180) but need not lie inside the grid. Fixed
/// FWHM 0.045..7°, A 0.25..4, and both etas 0..1, endpoints included.
///
/// Requires at least 40 training points and one per group. N <= 50,000,
/// G <= 256, N*G <= 4M and N*G² <= 120M include the holdout. The active-set
/// solver also imposes its own bounded-work and certificate checks. Invalid,
/// unsupported or non-identifiable inputs return no partial solution.
/// The normalized training condition must be <= 1e4. Its square times the
/// worst relative KKT must be <= 1e-4. These are numerical safeguards,
/// not uncertainty bounds on the recovered areas.
pub fn fit_v1(q: Request<'_>) -> Result<Report> {
    fit_impl(q, false).map(|(report, _)| report)
}

/// Compute the ordinary fit plus a read-only fixed-design sensitivity
/// diagnostic. No observations, fit values, request identity or stopping
/// decisions are changed by opting in. The existing fit size caps apply.
pub fn fit_with_joint_holdout_gain_v1(q: Request<'_>) -> Result<(Report, JointHoldoutGain)> {
    fit_impl(q, true)
}

fn fit_impl(q: Request<'_>, joint_gain: bool) -> Result<(Report, JointHoldoutGain)> {
    let train_rows = validate(&q)?;
    let target: Vec<_> = train_rows
        .iter()
        .map(|&i| weighted_datum(q.intensity[i] - q.fixed_background[i], q.sigma[i]))
        .collect::<Result<_>>()?;
    let columns = q
        .groups
        .iter()
        .map(|group| column(group, q.x_deg))
        .collect::<Result<Vec<_>>>()?;
    let weighted = columns
        .iter()
        .map(|c| weighted_column(&q, &train_rows, c).map(|(values, _)| values))
        .collect::<Result<Vec<_>>>()?;
    // Both checks see the same whitened design, never held-out rows.
    let (rank, condition, correlations) =
        diagnostics_by_id(&weighted, &vec![1.; train_rows.len()], |j| &q.groups[j].id)?;
    ensure!(
        rank == q.groups.len(),
        "XRD_PAWLEY_EQ17_RANK: {rank}/{}",
        q.groups.len()
    );
    let condition = condition.ok_or_else(|| anyhow::anyhow!("XRD_PAWLEY_EQ17_RANK"))?;
    // Even formally independent peaks are unsafe to split when the squared
    // normalized singular ratio is below the relative solver tolerance.
    ensure!(
        condition.is_finite() && condition <= 1. / KKT.sqrt(),
        "XRD_PAWLEY_EQ17_CONDITION"
    );
    let result = long_pawley::solve(weighted, &target, || false)
        .map_err(|why| anyhow::anyhow!("XRD_PAWLEY_EQ17_SOLVE: {why}"))?;

    let mut projected = vec![0.; q.x_deg.len()];
    for (c, &area) in columns.iter().zip(&result.areas) {
        ensure!(area.is_finite() && area >= 0., NUMERIC);
        for (y, &p) in projected.iter_mut().zip(c) {
            *y += area * p
        }
    }
    let fitted: Vec<_> = projected
        .iter()
        .zip(q.fixed_background)
        .map(|(p, b)| p + b)
        .collect();
    let residual: Vec<_> = q
        .intensity
        .iter()
        .zip(&fitted)
        .map(|(y, v)| y - v)
        .collect();
    let emitted = emitted_kkt(&q, &train_rows, &target, &columns, &result.areas, &residual)?;
    let relative_kkt = result.relative_kkt.max(emitted);
    ensure!(relative_kkt <= KKT, "XRD_PAWLEY_EQ17_KKT");
    // A small residual gradient alone may stop NNLS one group too early
    // for a close doublet. Do not present an arbitrary zero as recovered.
    ensure!(
        condition.powi(2) * relative_kkt <= 1e-4,
        "XRD_PAWLEY_EQ17_CONDITION"
    );
    let train =
        metrics(&q, &residual, false)?.ok_or_else(|| anyhow::anyhow!("XRD_PAWLEY_EQ17_TRAIN"))?;
    let held_out = metrics(&q, &residual, true)?;
    // Nothing above depends on this diagnostic. Never use held-out weights
    // to select groups, adjust the solution or change stopping criteria.
    let groups = q
        .groups
        .iter()
        .zip(&columns)
        .zip(&result.areas)
        .map(|((g, c), &area)| GroupArea {
            id: g.id.clone(),
            centers_deg: g.lines.iter().map(|l| l.center_deg).collect(),
            area,
            training_support: if held_out.is_some() {
                training_support(&q, c)
            } else {
                TrainingSupport::Ratio(1.)
            },
        })
        .collect();
    let gain = if joint_gain {
        joint_gain::evaluate(&q, &train_rows, &columns)
    } else {
        JointHoldoutGain::NoHoldout
    };
    Ok((
        Report {
            method: METHOD,
            request_sha256: identity(&q),
            groups,
            projected,
            fitted,
            residual,
            train,
            held_out,
            intensity_rank: rank,
            intensity_condition: condition,
            correlations,
            relative_kkt,
            solves: result.solves,
        },
        gain,
    ))
}

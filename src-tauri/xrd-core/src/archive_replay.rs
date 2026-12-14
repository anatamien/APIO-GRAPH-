//! Algebraic replay of *stored* two-line WPD peaks, not a physical profile,
//! refinement, or comparison to observed counts. The caller must validate the
//! chosen archive branch, original grids, completed PV phases, Kα2 retention,
//! and SHIFT_AXIAL_DISPLACE with both higher corrections exactly zero.
//! No operator for this continuation is exposed to the ordinary fitter.
use anyhow::{Result, ensure};
use sha2::{Digest, Sha256};
use std::f64::consts::{FRAC_2_PI, LN_2, PI};

pub const METHOD: &str = "archived-signed-eq17-obs-doublet-t0-v1";
pub const MAX_ROWS: usize = 65_536;
/// Full-grid work, including both lines of zero-area and out-of-grid rows.
pub const MAX_LINE_TERMS: usize = 16_000_000;

#[derive(Clone, Copy, Debug)]
pub struct StoredReflection {
    pub location_deg: f64,
    pub d_a: f64,
    pub fwhm_deg: f64,
    /// Left/right half-width ratio, not the existing split Voigt convention.
    pub asymmetry: f64,
    pub eta_low: f64,
    pub eta_high: f64,
    /// Total stored IntensityObs, never Height or IntensityCal.
    pub intensity_obs: f64,
}

#[derive(Clone, Copy)]
pub struct Request<'a> {
    /// Original strictly increasing 2θ grid in degrees.
    pub x_deg: &'a [f64],
    /// Positive recorded per-point sigma, not inverse variances.
    pub sigma: &'a [f64],
    /// WPPF/Profile (or the matching phase WPFProfile), already peak-only.
    pub target: &'a [f64],
    pub lambda1_a: f64,
    pub lambda2_a: f64,
    pub ka2_over_ka1: f64,
    /// Add to both stored centers. Never shift the measurement grid.
    pub t0_deg: f64,
    pub rows: &'a [StoredReflection],
}

#[derive(Debug)]
pub struct Report {
    pub method: &'static str,
    /// Identity of the numeric request, not authentication of its source.
    pub request_sha256: String,
    /// Peak-only prediction in original grid order, including negative values.
    pub projected: Vec<f64>,
    /// 100 * ||(projected - target)/sigma||₂ / ||target/sigma||₂, not Rwp.
    pub weighted_rel_pct: f64,
    pub max_abs_error: f64,
    /// First maximum absolute error, zero-based.
    pub max_point_index: usize,
    pub points: usize,
    pub rows: usize,
    pub negative_eta_rows: usize,
    /// Either eta outside the closed physical interval, counted once per row.
    pub out_of_domain_eta_rows: usize,
    pub zero_area_rows: usize,
    /// Based on the archived Location before correction.
    pub outside_grid_rows: usize,
    /// Negative entries in the final summed projection.
    pub negative_points: usize,
    /// Negative, area-weighted individual line contributions before summing.
    pub negative_line_terms: usize,
}

// Local signed Eq. 17 continuation. The physical SplitPseudoVoigt accepts
// only convex mixtures and must not inherit these archival semantics.
struct Side {
    half_width: f64,
    lorentz: [f64; 2],
    gaussian: [f64; 2],
}

impl Side {
    fn new(h: f64, eta: f64, c: f64, center: f64, areas: [f64; 2]) -> Result<Self> {
        let scale = center / c;
        ensure!(
            h.is_normal() && h > 0. && scale.is_finite() && scale > 0.,
            "XRD_ARCHIVE_REPLAY_SHAPE"
        );
        let weighted = |factor: f64| -> Result<[f64; 2]> {
            let coeff = areas.map(|area| area * scale * factor);
            ensure!(
                coeff
                    .iter()
                    .zip(areas)
                    .all(|(&v, a)| v.is_finite() && (v != 0. || a == 0. || factor == 0.)),
                "XRD_ARCHIVE_REPLAY_NUMERIC"
            );
            Ok(coeff)
        };
        Ok(Self {
            half_width: h,
            lorentz: weighted(eta)?,
            gaussian: weighted((PI * LN_2).sqrt() * (1. - eta))?,
        })
    }
}

struct Doublet {
    low: Side,
    high: Side,
    centers: [f64; 2],
}

impl Doublet {
    fn prepare(r: &StoredReflection, q: &Request<'_>) -> Result<Self> {
        ensure!(
            r.location_deg > 0.
                && r.location_deg < 180.
                && r.d_a.is_finite()
                && r.d_a > q.lambda2_a / 2.
                && r.intensity_obs.is_finite()
                && r.intensity_obs >= 0.,
            "XRD_ARCHIVE_REPLAY_ROW"
        );
        let primary = r.location_deg + q.t0_deg;
        // Transfer only the Bragg separation from d, not a new primary
        // location computed from d or a wavelength ratio on the shifted angle.
        let bragg = |lambda: f64| 2. * (0.5 * lambda / r.d_a).asin().to_degrees();
        let secondary = primary + (bragg(q.lambda2_a) - bragg(q.lambda1_a));
        ensure!(
            primary > 0. && secondary > primary && secondary < 180.,
            "XRD_ARCHIVE_REPLAY_CENTER"
        );
        let first = r.intensity_obs / (1. + q.ka2_over_ka1);
        let second = q.ka2_over_ka1 * first;
        ensure!(
            second.is_finite() && (r.intensity_obs == 0. || (first > 0. && second > 0.)),
            "XRD_ARCHIVE_REPLAY_NUMERIC"
        );

        let a = r.asymmetry;
        let h = r.fwhm_deg;
        ensure!(
            a.is_finite() && a > 0. && h.is_finite() && h > 0.,
            "XRD_ARCHIVE_REPLAY_SHAPE"
        );
        let coefficient = |eta: f64| eta + (PI * LN_2).sqrt() * (1. - eta);
        let (cl, ch) = (coefficient(r.eta_low), coefficient(r.eta_high));
        ensure!(
            cl.is_finite() && cl > 0. && ch.is_finite() && ch > 0.,
            "XRD_ARCHIVE_REPLAY_SHAPE"
        );
        let (left, right) = (a / (1. + a), 1. / (1. + a));
        let norm = right * cl + left * ch;
        let center = (FRAC_2_PI * cl * ch / norm) / h;
        let areas = [first, second];
        let low = Side::new(h * left, r.eta_low, cl, center, areas)?;
        let high = Side::new(h * right, r.eta_high, ch, center, areas)?;
        // Bound both lines before evaluation. Reject an overflowing squared
        // distance rather than silently discarding a representable tail.
        let far_low = (secondary - q.x_deg[0]).max(0.);
        let far_high = (q.x_deg[q.x_deg.len() - 1] - primary).max(0.);
        ensure!(
            (far_low / low.half_width).powi(2).is_finite()
                && (far_high / high.half_width).powi(2).is_finite(),
            "XRD_ARCHIVE_REPLAY_NUMERIC"
        );
        Ok(Self {
            low,
            high,
            centers: [primary, secondary],
        })
    }

    fn contribution(&self, x: f64, line: usize) -> f64 {
        let d = x - self.centers[line];
        let s = if d < 0. { &self.low } else { &self.high };
        let z = (d / s.half_width).powi(2);
        let g = s.gaussian[line];
        let exponent = LN_2 * z;
        // Scale first in the remote wing if exp alone would underflow.
        // Beyond 1500 even f64::MAX times the exponential rounds to zero.
        let gaussian = if (700. ..1500.).contains(&exponent) && g.abs() > 1. {
            (g.abs().ln() - exponent).exp().copysign(g)
        } else {
            g * (-exponent).exp()
        };
        s.lorentz[line] / (1. + z) + gaussian
    }
}

fn weighted_norm_step(norm: f64, value: f64, sigma: f64) -> Result<f64> {
    let z = value / sigma;
    let next = norm.hypot(z);
    ensure!(
        next.is_finite() && (z != 0. || value == 0.),
        "XRD_ARCHIVE_REPLAY_NUMERIC"
    );
    Ok(next)
}

fn preflight(q: &Request<'_>) -> Result<f64> {
    let n = q.x_deg.len();
    let m = q.rows.len();
    ensure!(
        (1..=crate::MAX_POINTS).contains(&n)
            && (1..=MAX_ROWS).contains(&m)
            && n <= MAX_LINE_TERMS / 2 / m,
        "XRD_ARCHIVE_REPLAY_LIMIT"
    );
    ensure!(
        q.sigma.len() == n && q.target.len() == n,
        "XRD_ARCHIVE_REPLAY_GRID"
    );
    ensure!(
        (0.1..=5.).contains(&q.lambda1_a)
            && (0.1..=5.).contains(&q.lambda2_a)
            && q.lambda1_a < q.lambda2_a
            && q.ka2_over_ka1.is_finite()
            && q.ka2_over_ka1 > 0.
            && q.t0_deg.is_finite(),
        "XRD_ARCHIVE_REPLAY_GEOMETRY"
    );
    let mut norm = 0.;
    let mut previous = -1.;
    for i in 0..n {
        let x = q.x_deg[i];
        ensure!(
            (0. ..180.).contains(&x)
                && x > previous
                && q.sigma[i].is_finite()
                && q.sigma[i] > 0.
                && q.target[i].is_finite(),
            "XRD_ARCHIVE_REPLAY_GRID"
        );
        norm = weighted_norm_step(norm, q.target[i], q.sigma[i])?;
        previous = x;
    }
    ensure!(norm > 0., "XRD_ARCHIVE_REPLAY_TARGET");
    Ok(norm)
}

// NUL-terminated method; counts as u64 LE; optics and t0; contiguous x,
// sigma and target arrays; rows in field order. Every f64 is exact LE bits.
fn identity(q: &Request<'_>) -> String {
    let mut hash = Sha256::new();
    hash.update(METHOD.as_bytes());
    hash.update([0]);
    hash.update((q.x_deg.len() as u64).to_le_bytes());
    hash.update((q.rows.len() as u64).to_le_bytes());
    let mut numbers = |v: &[f64]| {
        for n in v {
            hash.update(n.to_le_bytes());
        }
    };
    numbers(&[q.lambda1_a, q.lambda2_a, q.ka2_over_ka1, q.t0_deg]);
    numbers(q.x_deg);
    numbers(q.sigma);
    numbers(q.target);
    for r in q.rows {
        numbers(&[
            r.location_deg,
            r.d_a,
            r.fwhm_deg,
            r.asymmetry,
            r.eta_low,
            r.eta_high,
            r.intensity_obs,
        ]);
    }
    format!("{:x}", hash.finalize())
}

/// Versioned diagnostic against one stored target. This retains all rows,
/// including tails of centers outside the measured interval. No clipping,
/// fitted coefficients, background or extra LP, and no inferred spectrum.
pub fn replay_stored_v1(q: Request<'_>) -> Result<Report> {
    let target_norm = preflight(&q)?;
    let peaks = q
        .rows
        .iter()
        .map(|r| Doublet::prepare(r, &q))
        .collect::<Result<Vec<_>>>()?;
    let points = q.x_deg.len();
    let mut projected = vec![0.; points];
    let mut negative_line_terms = 0;
    for peak in peaks {
        for (&x, y) in q.x_deg.iter().zip(&mut projected) {
            let first = peak.contribution(x, 0);
            let second = peak.contribution(x, 1);
            negative_line_terms += usize::from(first < 0.) + usize::from(second < 0.);
            *y += first + second;
            ensure!(y.is_finite(), "XRD_ARCHIVE_REPLAY_NUMERIC");
        }
    }
    let mut error_norm = 0.;
    let mut max_abs_error = 0.;
    let mut max_point_index = 0;
    for (i, &predicted) in projected.iter().enumerate() {
        let delta = predicted - q.target[i];
        error_norm = weighted_norm_step(error_norm, delta, q.sigma[i])?;
        if delta.abs() > max_abs_error {
            max_abs_error = delta.abs();
            max_point_index = i;
        }
    }
    let weighted_rel_pct = 100. * (error_norm / target_norm);
    ensure!(
        weighted_rel_pct.is_finite() && (weighted_rel_pct > 0. || error_norm == 0.),
        "XRD_ARCHIVE_REPLAY_NUMERIC"
    );
    let grid = q.x_deg[0]..=q.x_deg[points - 1];
    let physical = 0. ..=1.;
    Ok(Report {
        method: METHOD,
        request_sha256: identity(&q),
        points,
        rows: q.rows.len(),
        weighted_rel_pct,
        max_abs_error,
        max_point_index,
        negative_eta_rows: q
            .rows
            .iter()
            .filter(|r| r.eta_low < 0. || r.eta_high < 0.)
            .count(),
        out_of_domain_eta_rows: q
            .rows
            .iter()
            .filter(|r| !physical.contains(&r.eta_low) || !physical.contains(&r.eta_high))
            .count(),
        zero_area_rows: q.rows.iter().filter(|r| r.intensity_obs == 0.).count(),
        outside_grid_rows: q
            .rows
            .iter()
            .filter(|r| !grid.contains(&r.location_deg))
            .count(),
        negative_points: projected.iter().filter(|v| **v < 0.).count(),
        negative_line_terms,
        projected,
    })
}

use nalgebra::{DMatrix, linalg::SVD};

use super::{KKT, Request, whiten};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum JointHoldoutGain {
    NoHoldout,
    /// Maximum ratio of weighted L2 norms ||H d|| / ||T d|| over nonzero
    /// signed area perturbations d. T and H use the training and held rows
    /// of the same fixed design divided by their respective pointwise sigma.
    /// Zero means all represented held template ordinates are zero.
    ///
    /// Not a confidence bound, per-point RMS ratio, or estimate of noise.
    /// Directions can be infeasible for the nonnegative fit at a boundary.
    Ratio(f64),
    /// Weighting, scaling or factorization could not certify a finite,
    /// representable diagnostic. The fit itself is still available.
    Unrepresentable,
}

pub(super) fn evaluate(q: &Request<'_>, train: &[usize], columns: &[Vec<f64>]) -> JointHoldoutGain {
    let held: Vec<_> = (0..q.x_deg.len()).filter(|&i| q.held_out[i]).collect();
    if held.is_empty() {
        return JointHoldoutGain::NoHoldout;
    }

    calculate(q.sigma, train, &held, columns)
        .map_or(JointHoldoutGain::Unrepresentable, JointHoldoutGain::Ratio)
}

// If one order overflows or enters the subnormal range, try the other.
// Return rounded tiny entries separately from genuine zero support.
// Once a matrix is scaled against its dominant norm, tiny roundoff in its
// dimensionless tail is harmless (including underflow of subnormal tails).
fn scale_held(value: f64, sigma: f64, norm: f64) -> Option<f64> {
    if value == 0. {
        return Some(0.);
    }
    let white = value / sigma;
    let normalized = value / norm;
    let v = if white.is_normal() {
        white / norm
    } else if normalized.is_normal() {
        normalized / sigma
    } else {
        // Both quotients are tiny; a normal denominator avoids rounding
        // either intermediate. An infinite denominator implies an
        // insignificant entry (the parent bounds the template height).
        let d = sigma * norm;
        if d.is_normal() || d.is_infinite() {
            value / d
        } else {
            return None;
        }
    };
    v.is_finite().then_some(v)
}
fn calculate(sigma: &[f64], train: &[usize], held: &[usize], columns: &[Vec<f64>]) -> Option<f64> {
    // The parent fit already validated the full dense-work and memory caps,
    // the partition, and the rank. Keep the extra work strictly post-fit.
    let g = columns.len();
    let mut t = DMatrix::zeros(train.len(), g);
    let mut h = DMatrix::zeros(held.len(), g);
    let mut rounded_tiny = false;
    for (j, c) in columns.iter().enumerate() {
        for (i, &row) in train.iter().enumerate() {
            t[(i, j)] = whiten(c[row], sigma[row]).ok()?;
        }
        let norm = t.column(j).iter().fold(0.0_f64, |a, v| a.hypot(*v));
        if !norm.is_normal() {
            return None;
        }
        for i in 0..train.len() {
            t[(i, j)] /= norm;
        }
        for (i, &row) in held.iter().enumerate() {
            let raw = c[row];
            let value = scale_held(raw, sigma[row], norm)?;
            rounded_tiny |= raw > 0. && (value == 0. || value.is_subnormal());
            h[(i, j)] = value;
        }
    }

    let h_scale = h.amax();
    // If tiny entries were rounded, the sum of their possible relative
    // effects (even under the full matrix size and train condition caps)
    // is negligible only when the held design has a much larger scale.
    if rounded_tiny && h_scale < 2_f64.powi(-900) {
        return None;
    }
    if h_scale == 0. {
        return Some(0.);
    }
    for v in h.iter_mut() {
        *v /= h_scale;
    }

    // Orthogonal reductions preserve both norms. The train R factor has
    // the same singular values as T, with right singular vectors V. With
    // d = V diag(1/s) u, the denominator is ||u||. QR of H, including
    // rectangular R when held rows < groups, bounds both subsequent SVDs.
    let t_svd = SVD::try_new(t.qr().r(), false, true, 1e-15, 2_000)?;
    let s = t_svd.singular_values;
    if !(s.min() > 0. && s.max() / s.min() <= 1. / KKT.sqrt()) {
        return None;
    }
    let mut reduced = h.qr().r() * t_svd.v_t?.transpose();
    for (j, &s) in s.iter().enumerate() {
        for v in reduced.column_mut(j).iter_mut() {
            *v /= s;
        }
    }
    let scaled_gain = SVD::try_new(reduced, false, false, 1e-15, 2_000)?
        .singular_values
        .max();
    let gain = h_scale * scaled_gain;
    gain.is_normal().then_some(gain)
}

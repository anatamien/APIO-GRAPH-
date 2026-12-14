//! Conditional Lorentzian specimen-width oracle. Not a raw-profile or instrument fit.
//! Internally p = [K * lambda / D, strain], y_i = radians(L_i) * cos(theta_i).
use crate::{calibration::CalibrationResult, profile};
use nalgebra::{DMatrix, DVector};
const K: f64 = 0.9;
const MAX_COND: f64 = 1e4;
const Z_TWO: f64 = 1.959963984540054;
const Z_ONE: f64 = 1.6448536269514722;

/// Reviewed, isolated reflection widths for one phase, with the instrument
/// Gaussian component already accounted for when estimating each Lorentzian
/// specimen FWHM. Do not pass full measured FWHM or one shared profile width.
#[derive(Debug, Clone)]
pub struct WidthSeries {
    pub phase_id: String,
    pub reviewed_isolated: bool,
    pub geometry: String,
    pub instrument: String,
    pub conditions: String,
    pub wavelength_a: f64,
    pub calibration_source_sha256: String,
    pub window_deg: [f64; 2],
    pub zero_bound_deg: f64,
    pub two_theta_deg: Vec<f64>,
    pub lorentz_deg: Vec<f64>,
    /// Absolute, full covariance in deg², including shared calibration error.
    pub covariance_deg2: DMatrix<f64>,
    pub held_out: Vec<usize>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    Calibration,
    Scope,
    Extrapolation,
    Widths,
    Split,
    Noise,
    Unidentifiable,
    Validation,
    Negative,
    Numeric,
}

#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum Nonnegative {
    Interior { value: f64, interval95: [f64; 2] },
    UpperOnly { upper95_nominal: f64 },
}
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum Size {
    Interior { angstrom: f64, interval95: [f64; 2] },
    LowerOnly { lower95_nominal: f64 },
}
#[derive(Debug)]
pub struct ResultWh {
    pub method: &'static str,
    pub phase_id: String,
    pub calibration_source_sha256: String,
    pub notes: Vec<&'static str>,
    pub inverse_size_per_a: Nonnegative,
    pub size: Size,
    pub strain: Nonnegative,
    // These are conditional moments of the *unconstrained* [1/D, strain]
    // contrast, not symmetric intervals on a parameter at its lower bound.
    pub conditional_covariance: [[f64; 2]; 2],
    pub scaled_condition: f64,
    pub training_chi_square: f64,
    pub training_degrees_of_freedom: usize,
    pub max_held_z: f64,
    pub held_residual_deg: Vec<f64>,
    pub held_covariance_deg2: DMatrix<f64>,
}

pub(crate) fn scope(i: &WidthSeries, cal: &CalibrationResult) -> Result<(), Refusal> {
    if cal.version != 1
        || cal.method != "gaussian-caglioti-v1"
        || cal.engine_version != "apio-xrd-calibration-1"
        || cal.rank != 3
        || !cal.validation.passed
        || !cal.validation.within_range
        || !matches!(cal.covariance_model, "known-sigma-linear" | "delta-method")
        || cal
            .covariance
            .as_ref()
            .is_none_or(|c| c.iter().flatten().any(|v| !v.is_finite()))
        || cal.source_sha256.len() != 64
        || !cal.source_sha256.bytes().all(|v| v.is_ascii_hexdigit())
        || cal.source_sha256 != i.calibration_source_sha256
    {
        return Err(Refusal::Calibration);
    }
    if i.geometry != "bragg-brentano-symmetric"
        || cal.request.geometry != i.geometry
        || !(0.1..=5.).contains(&i.wavelength_a)
        || cal.request.wavelength != i.wavelength_a
        || i.instrument.trim().is_empty()
        || cal.request.instrument != i.instrument
        || i.conditions.trim().is_empty()
        || cal.request.conditions != i.conditions
    {
        return Err(Refusal::Scope);
    }
    let [left, right] = i.window_deg;
    let [low, high] = cal.range;
    let [padded_lo, padded_hi] = profile::voigt_instrument_domain(left, right, i.zero_bound_deg)
        .map_err(|_| Refusal::Extrapolation)?;
    if !(0.0..=170.).contains(&low)
        || !(0.0..=170.).contains(&high)
        || low >= high
        || padded_lo < low
        || padded_hi > high
    {
        return Err(Refusal::Extrapolation);
    }
    profile::validate_caglioti(cal.coefficients, [padded_lo, padded_hi], true)
        .map_err(|_| Refusal::Calibration)
}

pub(crate) fn check_split(n: usize, held_out: &[usize]) -> Result<Vec<bool>, Refusal> {
    if !(5..=512).contains(&n) {
        return Err(Refusal::Split);
    }
    let mut held = vec![false; n];
    for &j in held_out {
        if j >= n || held[j] {
            return Err(Refusal::Split);
        }
        held[j] = true;
    }
    if held[0] || held[n - 1] || held_out.len() < 2 || n - held_out.len() < 3 {
        return Err(Refusal::Split);
    }
    Ok(held)
}

fn partition(i: &WidthSeries) -> Result<(Vec<usize>, Vec<usize>), Refusal> {
    let n = i.two_theta_deg.len();
    let [left, right] = i.window_deg;
    if !i.reviewed_isolated
        || i.phase_id.trim().is_empty()
        || i.phase_id.len() > 128
        || !(5..=512).contains(&n)
        || i.lorentz_deg.len() != n
        || i.lorentz_deg.iter().any(|&v| !v.is_finite() || v < 0.)
        || i.two_theta_deg.iter().any(|v| !(left..=right).contains(v))
    {
        return Err(Refusal::Widths);
    }
    if i.two_theta_deg.windows(2).any(|p| p[0] >= p[1]) {
        return Err(Refusal::Unidentifiable);
    }
    let held = check_split(n, &i.held_out)?;
    let c = &i.covariance_deg2;
    if c.shape() != (n, n)
        || !c.iter().all(|v| v.is_finite())
        || c.diagonal().iter().any(|v| *v <= 0.)
        || (0..n).any(|r| {
            (0..r).any(|s| {
                (c[(r, s)] - c[(s, r)]).abs() > 1e-12 * c[(r, r)].sqrt() * c[(s, s)].sqrt()
            })
        })
        || c.clone().cholesky().is_none()
    {
        return Err(Refusal::Noise);
    }
    Ok(((0..n).filter(|&j| !held[j]).collect(), i.held_out.clone()))
}

// Conditional known-noise statements. Do not assign a finite D when the
// intercept is indistinguishable from zero. Never silently force a bad fit to 0.
fn summarize(value: f64, var: f64) -> Result<Nonnegative, Refusal> {
    if !value.is_finite() || !var.is_finite() || var <= 0. {
        return Err(Refusal::Numeric);
    }
    let sd = var.sqrt();
    let [lo, hi] = [value - Z_TWO * sd, value + Z_TWO * sd];
    if !lo.is_finite() || !hi.is_finite() {
        return Err(Refusal::Numeric);
    }
    if hi < 0. {
        return Err(Refusal::Negative);
    }
    if lo > 0. {
        Ok(Nonnegative::Interior {
            value,
            interval95: [lo, hi],
        })
    } else {
        // Conservative nonnegative upper bound, not a measured positive value.
        Ok(Nonnegative::UpperOnly {
            upper95_nominal: value.max(0.) + Z_ONE * sd,
        })
    }
}

fn inverse(x: f64) -> Result<f64, Refusal> {
    let r = x.recip();
    if r.is_finite() && r > 0. {
        Ok(r)
    } else {
        Err(Refusal::Numeric)
    }
}

fn gls(
    a: &DMatrix<f64>,
    c: DMatrix<f64>,
    observations: &DVector<f64>,
) -> Result<(DMatrix<f64>, f64, f64), Refusal> {
    let l = c.cholesky().ok_or(Refusal::Noise)?.l();
    let aw = l.solve_lower_triangular(a).ok_or(Refusal::Noise)?;
    let scale = DMatrix::from_diagonal(&DVector::from_iterator(
        2,
        aw.column_iter().map(|x| x.norm().recip()),
    ));
    if !scale.iter().all(|x| x.is_finite()) || scale.diagonal().min() <= 0. {
        return Err(Refusal::Unidentifiable);
    }
    let design = &aw * &scale;
    if !design.iter().all(|x| x.is_finite()) {
        return Err(Refusal::Numeric);
    }
    let svd = design
        .try_svd(true, true, f64::EPSILON, 256)
        .ok_or(Refusal::Numeric)?;
    let sv = &svd.singular_values;
    let cond = sv.max() / sv.min();
    if !cond.is_finite() || cond >= MAX_COND {
        return Err(Refusal::Unidentifiable);
    }
    let inv = svd
        .pseudo_inverse(0.)
        .map_err(|_| Refusal::Unidentifiable)?;
    // Right-multiply by L^-1 using its transpose as a triangular solve, not
    // an explicit dense inverse. There are only two right-hand sides.
    let operator = l
        .transpose()
        .solve_upper_triangular(&(scale * inv).transpose())
        .ok_or(Refusal::Noise)?
        .transpose();
    let yw = l
        .solve_lower_triangular(observations)
        .ok_or(Refusal::Numeric)?;
    let train_chi_square = (yw - aw * (&operator * observations)).norm_squared();
    if !train_chi_square.is_finite() {
        return Err(Refusal::Numeric);
    }
    Ok((operator, cond, train_chi_square))
}

/// Fits exactly one phase with independent isolated peaks and a supplied full
/// covariance matrix. No estimated sample variance or heuristic error weights.
pub fn estimate(i: &WidthSeries, calibration: &CalibrationResult) -> Result<ResultWh, Refusal> {
    scope(i, calibration)?;
    let (train, held) = partition(i)?;
    let n = i.two_theta_deg.len();
    let theta = DVector::from_iterator(n, i.two_theta_deg.iter().map(|v| v.to_radians() / 2.));
    let f = theta.map(|v| v.cos().to_radians());
    let c = DMatrix::from_fn(n, n, |r, s| {
        let v = 0.5 * i.covariance_deg2[(r, s)] + 0.5 * i.covariance_deg2[(s, r)];
        (f[r] * v) * f[s]
    });
    let y = f.component_mul(&DVector::from_column_slice(&i.lorentz_deg));
    let x = DMatrix::from_fn(n, 2, |r, k| if k == 0 { 1. } else { 4. * theta[r].sin() });
    let (b, cond, training_chi_square) = gls(
        &DMatrix::from_fn(train.len(), 2, |r, k| x[(train[r], k)]),
        DMatrix::from_fn(train.len(), train.len(), |r, s| c[(train[r], train[s])]),
        &DVector::from_iterator(train.len(), train.iter().map(|&j| y[j])),
    )?;
    // Conservative gross-misfit guard for absolute Gaussian errors, not an
    // instrument certificate or an exact p-value. Laurent–Massart (2000),
    // doi:10.1214/aos/1015957395: upper-tail threshold k+2*sqrt(k*t)+2*t.
    let training_degrees_of_freedom = train.len() - 2;
    let k = training_degrees_of_freedom as f64;
    let t = 1e6_f64.ln();
    if training_chi_square > k + 2. * (k * t).sqrt() + 2. * t {
        return Err(Refusal::Validation);
    }
    let mut linear = DMatrix::zeros(2, n);
    for (k, &j) in train.iter().enumerate() {
        linear.set_column(j, &b.column(k));
    }
    // Held-out residual is a contrast of the full covariance: train and test
    // widths can share the same calibration uncertainty.
    let prediction = DMatrix::from_fn(held.len(), 2, |r, k| x[(held[r], k)]) * &linear;
    let h = DMatrix::from_fn(held.len(), n, |r, j| {
        (f64::from(held[r] == j) - prediction[(r, j)]) / f[held[r]]
    });
    let delta = &h * &y;
    let hc = &h * &c * h.transpose();
    if !hc.iter().chain(delta.iter()).all(|x| x.is_finite()) || hc.clone().cholesky().is_none() {
        return Err(Refusal::Noise);
    }
    let mut max_z = 0_f64;
    for r in 0..held.len() {
        let z = delta[r].abs() / hc[(r, r)].sqrt();
        if !z.is_finite() {
            return Err(Refusal::Numeric);
        }
        max_z = max_z.max(z);
    }
    if max_z > 3. {
        return Err(Refusal::Validation);
    }
    let mut moments = linear;
    moments.row_mut(0).scale_mut(1. / (K * i.wavelength_a));
    let p = &moments * y;
    let cov = &moments * &c * moments.transpose();
    if !cov.iter().all(|x| x.is_finite()) || cov.clone().cholesky().is_none() {
        return Err(Refusal::Numeric);
    }
    let inv = summarize(p[0], cov[(0, 0)])?;
    let strain = summarize(p[1], cov[(1, 1)])?;
    let size = match inv {
        Nonnegative::Interior {
            value,
            interval95: [a, b],
        } => Size::Interior {
            angstrom: inverse(value)?,
            interval95: [inverse(b)?, inverse(a)?],
        },
        Nonnegative::UpperOnly { upper95_nominal } => Size::LowerOnly {
            lower95_nominal: inverse(upper95_nominal)?,
        },
    };
    Ok(ResultWh {
        method: "lorentzian-size-strain-v1",
        phase_id: i.phase_id.clone(),
        calibration_source_sha256: calibration.source_sha256.clone(),
        notes: vec![
            "Conditional isotropic Lorentzian model with K=0.9 and absolute supplied width covariance; experimental instrument accuracy and peak assignments are not certified by this fit.",
            "One-sided limits are nominal, not validated coverage near the nonnegative boundary; held-out standardized residuals are a diagnostic, not simultaneous confidence intervals.",
        ],
        inverse_size_per_a: inv,
        size,
        strain,
        conditional_covariance: [[cov[(0, 0)], cov[(0, 1)]], [cov[(1, 0)], cov[(1, 1)]]],
        scaled_condition: cond,
        training_chi_square,
        training_degrees_of_freedom,
        max_held_z: max_z,
        held_residual_deg: delta.as_slice().to_vec(),
        held_covariance_deg2: hc,
    })
}

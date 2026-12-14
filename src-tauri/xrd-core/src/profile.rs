//! Area-normalized symmetric primitives for new, explicitly selected methods.
//! Legacy structural/WPD kernels are deliberately not rewritten here.
use anyhow::{Result, ensure};
use errorfunctions::ComplexErrorFunctions;
use nalgebra::Complex;
use serde::{Deserialize, Serialize};

/// Shared native search bound; FCJ's resolution guarantee relies on this floor.
pub const MIN_SPECIMEN_WIDTH_DEG: f64 = 0.045;

#[derive(Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum ProfileModel {
    Voigt,
    SplitVoigt,
    FcjVoigt,
}

/// Constrained empirical two-piece Voigt. R is right/left half-width; both
/// component widths stretch together on each side. Unit area on the real line,
/// continuous at the mode (not a centroid), with exact symmetric dispatch.
/// This is not a physical axial-divergence/instrument convolution model.
pub fn split_voigt(offset: f64, g: f64, l: f64, ratio: f64) -> Result<f64> {
    ensure!(
        ratio.is_finite() && (0.25..=4.).contains(&ratio),
        "XRD_PROFILE_ASYMMETRY"
    );
    if ratio == 1. {
        return voigt(offset, g, l);
    }
    let right = ratio.sqrt();
    let left = 1. / right;
    let scale = if offset < 0. { left } else { right };
    Ok((2. / (left + right)) * voigt(offset / scale, g, l)?)
}

/// Gaussian–Cauchy convolution with component FWHM in the offset's units.
/// Unlike TCH this evaluates the Voigt function, not a pseudo-Voigt mixture.
/// Both-zero widths describe a delta distribution and are not a finite density.
pub fn voigt(offset: f64, gaussian_width: f64, lorentzian_width: f64) -> Result<f64> {
    ensure!(
        offset.is_finite()
            && gaussian_width.is_finite()
            && lorentzian_width.is_finite()
            && gaussian_width >= 0.
            && lorentzian_width >= 0.
            && gaussian_width.max(lorentzian_width) > 0.,
        "XRD_PROFILE_RANGE"
    );
    if gaussian_width == 0. {
        return lorentzian(offset, lorentzian_width);
    }
    if lorentzian_width == 0. {
        return gaussian(offset, gaussian_width);
    }
    let root_ln2 = std::f64::consts::LN_2.sqrt();
    let real = (offset / gaussian_width) * (2. * root_ln2);
    let imaginary = (lorentzian_width / gaussian_width) * root_ln2;
    ensure!(
        real.is_finite() && imaginary.is_finite(),
        "XRD_PROFILE_RANGE"
    );
    let w = Complex::new(real, imaginary).w().re;
    let value = w * (2. * root_ln2 / std::f64::consts::PI.sqrt()) / gaussian_width;
    ensure!(value.is_finite() && value >= 0., "XRD_PROFILE_RANGE");
    Ok(value)
}
fn inputs(offset: f64, width: f64) -> Result<()> {
    ensure!(
        offset.is_finite() && width.is_finite() && width > 0.,
        "XRD_PROFILE_RANGE"
    );
    Ok(())
}
fn density(log: f64) -> Result<f64> {
    let value = log.exp();
    ensure!(value.is_finite(), "XRD_PROFILE_RANGE");
    Ok(value)
}
pub fn gaussian(offset: f64, width: f64) -> Result<f64> {
    inputs(offset, width)?;
    let u = offset / width;
    density(
        (4. * std::f64::consts::LN_2 / std::f64::consts::PI)
            .sqrt()
            .ln()
            - width.ln()
            - 4. * std::f64::consts::LN_2 * u * u,
    )
}
pub fn lorentzian(offset: f64, width: f64) -> Result<f64> {
    inputs(offset, width)?;
    let log_ratio = std::f64::consts::LN_2 + offset.abs().ln() - width.ln();
    let denominator = if log_ratio > 0. {
        2. * log_ratio + (-2. * log_ratio).exp().ln_1p()
    } else {
        (2. * log_ratio).exp().ln_1p()
    };
    density(std::f64::consts::FRAC_2_PI.ln() - width.ln() - denominator)
}
pub fn pseudo_voigt(offset: f64, width: f64, eta: f64) -> Result<f64> {
    ensure!(
        eta.is_finite() && (0. ..=1.).contains(&eta),
        "XRD_PROFILE_ETA"
    );
    Ok((1. - eta) * gaussian(offset, width)? + eta * lorentzian(offset, width)?)
}
/// Conservative two-sided omitted area. Lorentzian part is exact; Gaussian
/// uses erfc(t) <= exp(-t²), avoiding an unverified numerical erf approximation.
pub fn tail_bound(half: f64, width: f64, eta: f64) -> Result<f64> {
    inputs(half, width)?;
    ensure!(
        half >= 0. && eta.is_finite() && (0. ..=1.).contains(&eta),
        "XRD_PROFILE_RANGE"
    );
    if half == 0. {
        return Ok(1.);
    }
    let u = half / width;
    let g = (-4. * std::f64::consts::LN_2 * u * u).exp();
    let l = std::f64::consts::FRAC_2_PI * ((width / half) / 2.).atan();
    Ok(((1. - eta) * g + eta * l).clamp(0., 1.))
}
/// Thompson–Cox–Hastings approximation, not an exact Voigt evaluation.
pub fn tch(g: f64, l: f64) -> Result<(f64, f64)> {
    ensure!(
        g.is_finite() && l.is_finite() && g >= 0. && l >= 0. && g.max(l) > 0.,
        "XRD_PROFILE_RANGE"
    );
    if l == 0. {
        return Ok((g, 0.));
    }
    if g == 0. {
        return Ok((l, 1.));
    }
    let scale = g.max(l);
    let a = g / scale;
    let b = l / scale;
    let width = scale
        * (a.powi(5)
            + 2.69269 * a.powi(4) * b
            + 2.42843 * a.powi(3) * b * b
            + 4.47163 * a * a * b.powi(3)
            + 0.07842 * a * b.powi(4)
            + b.powi(5))
        .powf(0.2);
    ensure!(width.is_finite() && width > 0., "XRD_PROFILE_RANGE");
    let r = l / width;
    Ok((
        width,
        (1.36603 * r - 0.47719 * r * r + 0.11116 * r.powi(3)).clamp(0., 1.),
    ))
}
pub fn caglioti_squared(c: [f64; 3], angle: f64) -> Result<f64> {
    ensure!(
        angle.is_finite() && (0. ..=170.).contains(&angle) && c.iter().all(|v| v.is_finite()),
        "XRD_PROFILE_VARIANCE"
    );
    let t = (angle.to_radians() / 2.).tan();
    let value = instrument_variance(c, t);
    ensure!(value.is_finite(), "XRD_PROFILE_VARIANCE");
    Ok(value)
}
fn validate_polynomial(c: [f64; 3], range: [f64; 2], positive: bool, maximum: f64) -> Result<()> {
    let [lo, hi] = range;
    ensure!(
        lo.is_finite()
            && hi.is_finite()
            && lo >= 0.
            && lo < hi
            && hi <= maximum
            && c.iter().all(|v| v.is_finite()),
        "XRD_PROFILE_VARIANCE"
    );
    let mut values = vec![
        instrument_variance(c, (lo.to_radians() / 2.).tan()),
        instrument_variance(c, (hi.to_radians() / 2.).tan()),
    ];
    if c[0] > 0. {
        let t = -c[1] / (2. * c[0]);
        let lower = (lo.to_radians() / 2.).tan();
        let upper = (hi.to_radians() / 2.).tan();
        if t > lower && t < upper {
            values.push(instrument_variance(c, t));
        }
    }
    ensure!(
        values
            .iter()
            .all(|v| v.is_finite() && if positive { *v > 0. } else { *v >= 0. }),
        "XRD_PROFILE_VARIANCE"
    );
    Ok(())
}

/// Caglioti in tan(theta); shared Horner evaluation for v4 validation and use.
pub(crate) fn instrument_variance(c: [f64; 3], t: f64) -> f64 {
    (c[0] * t + c[1]) * t + c[2]
}
pub fn validate_caglioti(c: [f64; 3], range: [f64; 2], positive: bool) -> Result<()> {
    validate_polynomial(c, range, positive, 170.)
}
pub fn voigt_instrument_domain(min: f64, max: f64, zero: f64) -> Result<[f64; 2]> {
    ensure!(
        min.is_finite()
            && max.is_finite()
            && zero.is_finite()
            && min >= 0.
            && min < max
            && max <= 170.
            && (0. ..=1.).contains(&zero),
        "XRD_PROFILE_VARIANCE"
    );
    Ok([
        (min - 10. - zero).max(0.),
        (max + 10. + zero).min(2. * 0.999_f64.asin().to_degrees()),
    ])
}
pub fn validate_voigt_instrument(c: [f64; 3], min: f64, max: f64, zero: f64) -> Result<()> {
    validate_polynomial(
        c,
        voigt_instrument_domain(min, max, zero)?,
        false,
        2. * 0.999_f64.asin().to_degrees(),
    )
}

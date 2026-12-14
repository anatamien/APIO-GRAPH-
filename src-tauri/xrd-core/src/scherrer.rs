//! Apparent coherent-domain size from a reviewed, observed single-line FWHM.
//! This is not a peak fitter and does not infer a spectrum or certify isolation.

#[derive(Debug, Clone, Copy)]
pub enum Spectrum {
    SingleLine { wavelength_a: f64 },
    UnknownOrUnresolved,
}

#[derive(Debug, Clone, Copy)]
pub struct EstimateInput {
    pub k: f64,
    pub spectrum: Spectrum,
    pub two_theta_deg: f64,
    /// Full width at half maximum of the measured line, without deconvolution.
    pub observed_fwhm_deg: f64,
    /// Maximum spacing near the half-height crossings, not a nominal header step.
    pub max_step_deg: f64,
    /// Caller asserts the observed width comes from a distinct, reviewed line.
    pub reviewed_isolated: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    Isolation,
    Spectrum,
    ShapeFactor,
    Angle,
    Width,
    Sampling,
    Numeric,
}

#[derive(Debug, Clone, Copy, serde::Serialize)]
pub struct Estimate {
    pub method: &'static str,
    pub width_kind: &'static str,
    pub k: f64,
    pub wavelength_a: f64,
    pub two_theta_deg: f64,
    pub observed_fwhm_deg: f64,
    pub max_step_deg: f64,
    pub apparent_size_nm: f64,
    pub limitations: [&'static str; 3],
}

fn positive(v: f64) -> bool {
    v.is_finite() && v > 0.0
}

/// Scalar approximation only. The sampling rule (at least five intervals per
/// FWHM) is a refusal floor, not evidence of resolvability or known uncertainty.
pub fn estimate_v1(input: EstimateInput) -> Result<Estimate, Refusal> {
    if !input.reviewed_isolated {
        return Err(Refusal::Isolation);
    }
    let Spectrum::SingleLine { wavelength_a } = input.spectrum else {
        return Err(Refusal::Spectrum);
    };
    if !positive(wavelength_a) {
        return Err(Refusal::Spectrum);
    }
    if !positive(input.k) {
        return Err(Refusal::ShapeFactor);
    }
    if !positive(input.two_theta_deg) || input.two_theta_deg >= 180.0 {
        return Err(Refusal::Angle);
    }
    if !positive(input.observed_fwhm_deg) || input.observed_fwhm_deg >= 180.0 {
        return Err(Refusal::Width);
    }
    if !positive(input.max_step_deg) || input.max_step_deg > input.observed_fwhm_deg / 5.0 {
        return Err(Refusal::Sampling);
    }
    let apparent_size_nm = scherrer_length(
        input.k,
        wavelength_a,
        input.two_theta_deg,
        input.observed_fwhm_deg,
    ) / 10.0;
    if !apparent_size_nm.is_normal() || apparent_size_nm <= 0.0 {
        return Err(Refusal::Numeric);
    }
    Ok(Estimate {
        method: "scherrer-no-instrument-correction-v1",
        width_kind: "observed-fwhm-2theta-degrees",
        k: input.k,
        wavelength_a,
        two_theta_deg: input.two_theta_deg,
        observed_fwhm_deg: input.observed_fwhm_deg,
        max_step_deg: input.max_step_deg,
        apparent_size_nm,
        limitations: [
            "instrument-broadening-not-removed",
            "microstrain-not-separated",
            "not-particle-size",
        ],
    })
}

/// The legacy WPD call retains the exact original order of operations and its
/// old input behavior; the new reviewed estimator has its own validation.
pub(crate) fn scherrer_length(k: f64, wavelength: f64, two_theta_deg: f64, fwhm_deg: f64) -> f64 {
    k * wavelength / (fwhm_deg.to_radians() * (two_theta_deg.to_radians() / 2.0).cos())
}

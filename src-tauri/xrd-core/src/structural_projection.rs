//! Fixed, single-phase forward model only. No fit, hidden geometry defaults,
//! reflection generation, sample corrections, window normalization or wire type.
pub(crate) mod v1 {
    use crate::{crystal::factors::Factor, profile, profile_sum};
    use std::collections::HashSet;

    const MAX_STICKS: usize = 65_536;
    const MAX_TERMS: usize = 8_000_000;

    #[derive(Debug, Clone, Copy)]
    pub(crate) struct Geometry {
        pub wavelength_a: f64,
        /// Fixed total component widths, in degrees 2theta. Either may be zero.
        pub gaussian_fwhm_deg: f64,
        pub lorentzian_fwhm_deg: f64,
    }

    /// Final integrated column area; multiplicity and Lorentz-polarization
    /// must already be accounted for. Not a signed raw structure factor.
    #[derive(Debug, Clone, Copy, PartialEq)]
    pub(crate) struct PreparedStick {
        /// 1 / d² in Å⁻² (no 2π).
        pub q2: f64,
        pub area: f64,
    }

    #[derive(Debug, Clone, Copy)]
    pub(crate) struct SignedLp {
        pub hkl: [i32; 3],
        pub lorentz_polarization: f64,
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub(crate) enum Refusal {
        Limit,
        Grid(usize),
        Geometry,
        Pairing,
        Duplicate(usize),
        Factor(usize),
        Correction(usize),
        Stick(usize),
        Bragg(usize),
        Numeric,
    }

    /// Validate the grid and worst-case work before computing structure factors.
    /// Count all contributions, even when coincident centers share one kernel.
    pub(crate) fn preflight(
        two_theta_deg: &[f64],
        geometry: Geometry,
        stick_count: usize,
    ) -> Result<(), Refusal> {
        if two_theta_deg.is_empty()
            || two_theta_deg.len() > crate::MAX_POINTS
            || !(1..=MAX_STICKS).contains(&stick_count)
            || two_theta_deg.len() > MAX_TERMS / stick_count
        {
            return Err(Refusal::Limit);
        }
        let g = geometry.gaussian_fwhm_deg;
        let l = geometry.lorentzian_fwhm_deg;
        if !(0.1..=5.).contains(&geometry.wavelength_a)
            || !matches!(profile::voigt(0., g, l), Ok(height) if height > 0.)
            || profile::voigt(180., g, l).is_err()
        {
            return Err(Refusal::Geometry);
        }
        let mut previous = -1.;
        for (i, &x) in two_theta_deg.iter().enumerate() {
            if !(0.0..180.).contains(&x) || x <= previous {
                return Err(Refusal::Grid(i));
            }
            previous = x;
        }
        Ok(())
    }

    /// Each signed HKL contributes exactly |F|² × LP. Multiplicity is one:
    /// supply all wanted symmetry mates explicitly, with a matching LP table
    /// for the same fixed geometry. Never infer LP from the legacy fit.
    pub(crate) fn prepare_signed(
        factors: &[Factor],
        corrections: &[SignedLp],
    ) -> Result<Vec<PreparedStick>, Refusal> {
        if !(1..=MAX_STICKS).contains(&factors.len()) {
            return Err(Refusal::Limit);
        }
        if factors.len() != corrections.len() {
            return Err(Refusal::Pairing);
        }
        let mut seen = HashSet::with_capacity(factors.len());
        let mut sticks = Vec::with_capacity(factors.len());
        for (i, (f, correction)) in factors.iter().zip(corrections).enumerate() {
            if f.hkl != correction.hkl {
                return Err(Refusal::Pairing);
            }
            if f.hkl == [0; 3]
                || !f.q2.is_finite()
                || f.q2 <= 0.
                || !f.intensity.is_finite()
                || f.intensity < 0.
            {
                return Err(Refusal::Factor(i));
            }
            if !seen.insert(f.hkl) {
                return Err(Refusal::Duplicate(i));
            }
            let lp = correction.lorentz_polarization;
            if !lp.is_finite() || lp <= 0. {
                return Err(Refusal::Correction(i));
            }
            let area = f.intensity * lp;
            if !area.is_finite() || (area == 0. && f.intensity > 0.) {
                return Err(Refusal::Numeric);
            }
            sticks.push(PreparedStick { q2: f.q2, area });
        }
        Ok(sticks)
    }

    /// Density samples per degree 2theta, not bin counts. All provided sticks
    /// contribute over the entire supplied grid, even those centered outside it.
    /// An impossible Bragg condition refuses the whole call, never a partial sum.
    pub(crate) fn project(
        two_theta_deg: &[f64],
        geometry: Geometry,
        sticks: &[PreparedStick],
    ) -> Result<Vec<f64>, Refusal> {
        project_with_lorentz(two_theta_deg, geometry, sticks, |_| {
            Some(geometry.lorentzian_fwhm_deg)
        })
    }

    pub(crate) fn project_with_lorentz(
        two_theta_deg: &[f64],
        geometry: Geometry,
        sticks: &[PreparedStick],
        lorentz_for_center: impl Fn(f64) -> Option<f64>,
    ) -> Result<Vec<f64>, Refusal> {
        preflight(two_theta_deg, geometry, sticks.len())?;
        let mut lines = Vec::with_capacity(sticks.len());
        for (i, stick) in sticks.iter().enumerate() {
            if !stick.q2.is_finite() || stick.q2 <= 0. || !stick.area.is_finite() || stick.area < 0.
            {
                return Err(Refusal::Stick(i));
            }
            let sin_theta = 0.5 * geometry.wavelength_a * stick.q2.sqrt();
            if !(sin_theta > 0. && sin_theta < 1.) {
                return Err(Refusal::Bragg(i));
            }
            let center = 2. * sin_theta.asin().to_degrees();
            let l = lorentz_for_center(center)
                .filter(|v| {
                    v.is_finite() && *v >= 0. && (*v > 0. || geometry.gaussian_fwhm_deg > 0.)
                })
                .ok_or(Refusal::Geometry)?;
            lines.push(profile_sum::Line {
                center,
                gaussian: geometry.gaussian_fwhm_deg,
                lorentzian: l,
                area: stick.area,
            });
        }
        let values = profile_sum::sum(two_theta_deg, &lines, |offset, g, l| {
            profile::voigt(offset, g, l).unwrap_or(f64::NAN)
        });
        if !values.iter().all(|v| v.is_finite() && *v >= 0.) {
            return Err(Refusal::Numeric);
        }
        Ok(values)
    }
}

#[cfg(test)]
mod tests;

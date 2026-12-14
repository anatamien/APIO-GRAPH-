//! Continuous unit-area split pseudo-Voigt, Eq. 17 of the SmartLab Studio II
//! Powder XRD Rietveld Analysis manual (p. 39). This is a kernel only, not a
//! choice of instrument, spectral lines, peak intensities or refinement model.
//! Unlike the existing split Voigt, the asymmetry here is **left / right**.
use anyhow::{Result, ensure};
use errorfunctions::RealErrorFunctions;
use std::f64::consts::{FRAC_2_PI, FRAC_2_SQRT_PI, LN_2, PI};

#[derive(Clone, Copy, Debug)]
struct Side {
    half_width: f64,
    area: f64,
    eta: f64,
    peak_fraction: f64,
}

/// Unit area over all offsets, not over a sampled or truncated grid.
/// All widths, offsets and interval limits are in degrees of 2θ.
#[derive(Clone, Copy, Debug)]
pub struct SplitPseudoVoigt {
    low: Side,
    high: Side,
    center: f64,
}

impl SplitPseudoVoigt {
    /// H is the total FWHM; A is the low-angle over high-angle half-width.
    /// Both must be positive and finite, with both half-widths representable
    /// as normal floats and the common center height finite.
    /// Each eta is a Lorentzian **area** fraction on its side. Zero and one
    /// are the pure Gaussian and Lorentzian limits. Extrapolated archival
    /// etas outside `[0, 1]` are not valid inputs and are never clamped.
    pub fn new(fwhm_deg: f64, asymmetry: f64, eta_low: f64, eta_high: f64) -> Result<Self> {
        ensure!(fwhm_deg.is_finite() && fwhm_deg > 0., "XRD_PROFILE_RANGE");
        ensure!(
            asymmetry.is_finite() && asymmetry > 0.,
            "XRD_PROFILE_ASYMMETRY"
        );
        ensure!(
            (0. ..=1.).contains(&eta_low) && (0. ..=1.).contains(&eta_high),
            "XRD_PROFILE_ETA"
        );

        // For each half-profile the ratio of center height to area is
        // 2 c(eta)/(π half_width). Equal heights and unit total area fix
        // both side areas. Work in fractions of H to avoid H*A overflow.
        let c = |eta: f64| eta + (PI * LN_2).sqrt() * (1. - eta);
        let (cl, ch) = (c(eta_low), c(eta_high));
        let left = asymmetry / (1. + asymmetry);
        let right = 1. / (1. + asymmetry);
        let norm = left * ch + right * cl;
        let center = (FRAC_2_PI * cl * ch / norm) / fwhm_deg;
        // Compute the smaller area directly, not by cancellation.
        let (al, ah) = if left * ch < right * cl {
            let small = left * ch / norm;
            (small, 1. - small)
        } else {
            let small = right * cl / norm;
            (1. - small, small)
        };
        let low = Side {
            half_width: fwhm_deg * left,
            area: al,
            eta: eta_low,
            peak_fraction: eta_low / cl,
        };
        let high = Side {
            half_width: fwhm_deg * right,
            area: ah,
            eta: eta_high,
            peak_fraction: eta_high / ch,
        };
        ensure!(
            low.half_width.is_normal()
                && high.half_width.is_normal()
                && center.is_finite()
                && center > 0.,
            "XRD_PROFILE_RANGE"
        );
        Ok(Self { low, high, center })
    }

    /// Density per degree at a signed offset (negative = low angle).
    pub fn density(&self, offset_deg: f64) -> Result<f64> {
        ensure!(offset_deg.is_finite(), "XRD_PROFILE_RANGE");
        let s = if offset_deg < 0. { self.low } else { self.high };
        let d = offset_deg.abs();
        let z = (d / s.half_width).powi(2);
        // Keep a representable scaled tail even when z overflows or exp
        // underflows before multiplication by the peak height.
        let l = if d > s.half_width {
            let inv = s.half_width / d;
            self.center * inv * inv / (1. + inv * inv)
        } else {
            self.center / (1. + z)
        };
        let exponent = LN_2 * z;
        let g = if exponent > 700. {
            (self.center.ln() - exponent).exp()
        } else {
            self.center * (-exponent).exp()
        };
        Ok(g + s.peak_fraction * (l - g))
    }

    /// Preserve order and repeated offsets; do not normalize the returned samples.
    /// Accepts at most [`crate::MAX_POINTS`] finite offsets.
    pub fn densities(&self, offsets_deg: &[f64]) -> Result<Vec<f64>> {
        ensure!(offsets_deg.len() <= crate::MAX_POINTS, "XRD_PROFILE_RANGE");
        offsets_deg.iter().map(|&x| self.density(x)).collect()
    }

    /// Integrated probability on a finite, ordered offset interval. Splitting
    /// at zero avoids subtracting two almost-equal, nearly unit CDFs.
    pub fn interval_mass(&self, lo_deg: f64, hi_deg: f64) -> Result<f64> {
        ensure!(
            lo_deg.is_finite() && hi_deg.is_finite() && lo_deg <= hi_deg,
            "XRD_PROFILE_RANGE"
        );
        if lo_deg == hi_deg {
            return Ok(0.);
        }
        let mass = if hi_deg <= 0. {
            self.low.mass(-hi_deg, -lo_deg)
        } else if lo_deg >= 0. {
            self.high.mass(lo_deg, hi_deg)
        } else {
            self.low.mass(0., -lo_deg) + self.high.mass(0., hi_deg)
        };
        ensure!((0. ..=1.).contains(&mass), "XRD_PROFILE_RANGE");
        Ok(mass)
    }
}

impl Side {
    fn mass(self, near: f64, far: f64) -> f64 {
        let b = self.half_width;
        // atan(far/b)-atan(near/b), with neither an overflowing product
        // nor the cancellation of two angles close to π/2.
        let angle = if near >= b {
            let inv = b / near;
            (((far - near) / far) * inv).atan2(1. + inv * (b / far))
        } else {
            let scale = far.max(b);
            ((far - near) / scale).atan2(b / scale + (near / b) * (far / scale))
        };
        let lorentz = FRAC_2_PI * angle;
        let gaussian = erf_difference(near, far, b);
        self.area * (self.eta * lorentz + (1. - self.eta) * gaussian)
    }
}

fn erf_difference(near: f64, far: f64, half_width: f64) -> f64 {
    let start = LN_2.sqrt() * (near / half_width);
    let span = LN_2.sqrt() * ((far - near) / half_width);
    // For narrow bins evaluate the difference directly via the centered
    // Taylor expansion of erf. Keep span from the original endpoints.
    // At this cutoff the omitted term is O((span * (1 + start))^6).
    if span * (1. + start) < 1e-3 {
        let z = (start + span / 2.).powi(2);
        let d2 = span * span;
        return FRAC_2_SQRT_PI
            * span
            * (-z).exp()
            * (1. + d2 * ((2. * z - 1.) / 12. + d2 * (4. * z * z - 12. * z + 3.) / 480.));
    }
    let end = LN_2.sqrt() * (far / half_width);
    if start < 0.5 {
        RealErrorFunctions::erf(end) - RealErrorFunctions::erf(start)
    } else {
        // Factor exp(-start²) before subtracting Gaussian tails. Form
        // end² - start² from span, not two rounded large squares.
        let a = RealErrorFunctions::erfcx(start);
        let b = RealErrorFunctions::erfcx(end);
        let decay = -span * (2. * start + span);
        (-start * start).exp() * ((a - b) - b * decay.exp_m1())
    }
}

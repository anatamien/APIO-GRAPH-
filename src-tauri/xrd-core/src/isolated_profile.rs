//! Single isolated fixed-center Voigt line, in degrees 2theta, with known independent
//! observation errors. The instrument contributes only a specified Gaussian FWHM.
//! This is not a peak finder, a multiplet fit, or a test of instrument provenance.
use errorfunctions::ComplexErrorFunctions;
use nalgebra::Complex;
use std::f64::consts::{LN_2, PI};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PeakRefusal {
    Grid,
    Noise,
    Instrument,
    Window,
    Sampling,
    WeakSignal,
    Unresolved,
    ModelMismatch,
    IllConditioned,
    Numeric,
}

#[derive(Debug, Clone, Copy, serde::Serialize)]
pub struct PeakWidth {
    pub lorentz_fwhm_deg: f64,
    /// First-order variance from known intensity errors at fixed calibration.
    /// The caller must add the shared calibration covariance before interpreting L.
    pub conditional_variance_deg2: f64,
    /// Partial derivative dL/d(G^2), in inverse degrees, with nuisance terms refitted.
    pub d_lorentz_d_gaussian_square: f64,
    pub area: f64,
    pub background: f64,
    pub voigt_fwhm_deg: f64,
    pub reduced_chi_square: f64,
}

type Fit<T> = Result<T, PeakRefusal>;

const MAX_POINTS: usize = 8192;
const ITERATIONS: usize = 48;

struct Point {
    offset: f64,
    centered_y: f64,
    weight: f64,
    p: f64,
    dl: f64,
}

struct Window {
    points: Vec<Point>,
    mean_y: f64,
    weight: f64,
    sigma_scale: f64,
    half_span: f64,
    max_step: f64,
    gaussian: f64,
}

struct Trial {
    area: f64,
    mean_p: f64,
    mean_dl: f64,
    p_norm2: f64,
    slope: f64,
}

// z = (2*offset + i*L)*sqrt(ln2)/G. Re w(z) is scaled to unit area.
struct Kernel {
    t: f64,
    norm: f64,
    imaginary: f64,
}

impl Kernel {
    fn new(g: f64, l: f64) -> Self {
        let t = LN_2.sqrt() / g;
        Self {
            t,
            norm: 2. * t / PI.sqrt(),
            imaginary: l * t,
        }
    }
    fn z(&self, dx: f64) -> Complex<f64> {
        Complex::new(2. * dx * self.t, self.imaginary)
    }
    fn density(&self, dx: f64) -> f64 {
        self.norm * self.z(dx).w().re
    }
    fn evaluate(&self, dx: f64) -> (f64, f64) {
        let z = self.z(dx);
        let w = z.w();
        let prime = if z.norm_sqr() > 4096. {
            tail_derivatives(z).0
        } else {
            Complex::new(0., 2. / PI.sqrt()) - 2. * z * w
        };
        (self.norm * w.re, -self.norm * self.t * prime.im)
    }

    /// Return P_LL, P_(G²), P_L(G²). The heat equation gives P_(G²) =
    /// P_xx/(16 ln 2) = -P_LL/(4 ln 2), with both widths defined as FWHM.
    fn curvature(&self, dx: f64) -> (f64, f64, f64) {
        let z = self.z(dx);
        let (_, dd, ddd) = if z.norm_sqr() > 64. {
            tail_derivatives(z)
        } else {
            let w = z.w();
            let d = Complex::new(0., 2. / PI.sqrt()) - 2. * z * w;
            let dd = -2. * (w + z * d);
            (d, dd, -4. * d - 2. * z * dd)
        };
        let ll = -self.norm * self.t.powi(2) * dd.re;
        let lll = self.norm * self.t.powi(3) * ddd.im;
        (ll, -ll / (4. * LN_2), -lll / (4. * LN_2))
    }
}

// Recurrence derivatives subtract nearly equal terms far from the origin.
// Differentiate i/sqrt(pi) sum_n (2n-1)!! / (2^n z^(2n+1)) there instead.
// The density itself always uses the same Faddeeva implementation as profile::voigt.
fn tail_derivatives(z: Complex<f64>) -> (Complex<f64>, Complex<f64>, Complex<f64>) {
    let inv = z.inv();
    let inv2 = inv * inv;
    let mut term = Complex::new(0., 1. / PI.sqrt()) * inv;
    let (mut d, mut dd, mut ddd) = (
        Complex::<f64>::default(),
        Complex::<f64>::default(),
        Complex::<f64>::default(),
    );
    for n in 0..18 {
        let k = f64::from(2 * n + 1);
        d -= k * term;
        dd += k * (k + 1.) * term;
        ddd -= k * (k + 1.) * (k + 2.) * term;
        term *= 0.5 * k * inv2;
    }
    (d * inv, dd * inv2, ddd * inv2 * inv)
}

impl Window {
    fn prepare(x: &[f64], y: &[f64], sigma: &[f64], center: f64, g: f64) -> Fit<Self> {
        if !(41..=MAX_POINTS).contains(&x.len())
            || x.len() != y.len()
            || x.len() != sigma.len()
            || !center.is_finite()
            || !(0. ..=170.).contains(&center)
            || x.iter().any(|v| !(0. ..=170.).contains(v))
            || x.windows(2).any(|p| p[1] <= p[0])
            || y.iter().any(|v| !v.is_finite())
        {
            return Err(PeakRefusal::Grid);
        }
        if g <= 0. || !g.powi(2).is_normal() {
            return Err(PeakRefusal::Instrument);
        }
        if sigma.iter().any(|&v| v <= 0. || !v.powi(2).is_normal()) {
            return Err(PeakRefusal::Noise);
        }
        let half_span = (center - x[0]).min(x[x.len() - 1] - center);
        if half_span < 1.5 * g {
            return Err(PeakRefusal::Window);
        }
        let sigma_scale = sigma.iter().copied().fold(f64::INFINITY, f64::min);
        let max_step = x.windows(2).map(|p| p[1] - p[0]).fold(0., f64::max);
        let mut points = Vec::with_capacity(x.len());
        let (mut weight, mut sum_y) = (0., 0.);
        for ((&xi, &yi), &s) in x.iter().zip(y).zip(sigma) {
            let w = (sigma_scale / s).powi(2);
            if !w.is_normal() {
                return Err(PeakRefusal::Noise);
            }
            let delta = yi - y[0];
            weight += w;
            sum_y += w * delta;
            points.push(Point {
                offset: xi - center,
                centered_y: delta,
                weight: w,
                p: 0.,
                dl: 0.,
            });
        }
        let delta = sum_y / weight;
        let mean_y = y[0] + delta;
        if !mean_y.is_finite() {
            return Err(PeakRefusal::Numeric);
        }
        for row in &mut points {
            row.centered_y -= delta;
        }
        if points.iter().all(|v| v.centered_y == 0.) {
            return Err(PeakRefusal::WeakSignal);
        }
        Ok(Self {
            points,
            mean_y,
            weight,
            sigma_scale,
            half_span,
            max_step,
            gaussian: g,
        })
    }

    // Eliminate constant background and integrated intensity exactly at each L.
    // The sign of d(SSE)/dL for a positive area is the sign of the profiled slope.
    fn trial(&mut self, l: f64) -> Fit<Trial> {
        let kernel = Kernel::new(self.gaussian, l);
        let (mut sum, mut ds) = (0., 0.);
        for q in &mut self.points {
            (q.p, q.dl) = kernel.evaluate(q.offset);
            sum += q.weight * q.p;
            ds += q.weight * q.dl;
        }
        let mean_p = sum / self.weight;
        let mean_dl = ds / self.weight;
        let (mut p_norm2, mut cross) = (0., 0.);
        for q in &self.points {
            let p = q.p - mean_p;
            p_norm2 += q.weight * p * p;
            cross += q.weight * p * q.centered_y;
        }
        if !p_norm2.is_normal() {
            return Err(PeakRefusal::IllConditioned);
        }
        let area = cross / p_norm2;
        let slope = self
            .points
            .iter()
            .map(|q| q.weight * (q.dl - mean_dl) * (area * (q.p - mean_p) - q.centered_y))
            .sum::<f64>();
        if !slope.is_finite() || !area.is_finite() {
            return Err(PeakRefusal::Numeric);
        }
        Ok(Trial {
            area,
            mean_p,
            mean_dl,
            p_norm2,
            slope,
        })
    }

    fn solve(&mut self) -> Fit<PeakWidth> {
        let mut low = 0.;
        let mut high = self.half_span / 1.5;
        let start = self.trial(low)?;
        if start.area <= 0. {
            return Err(PeakRefusal::WeakSignal);
        }
        if start.slope >= 0. {
            return Err(PeakRefusal::Unresolved);
        }
        if self.trial(high)?.slope <= 0. {
            return Err(PeakRefusal::Window);
        }
        for _ in 0..ITERATIONS {
            let mid = (low + high) * 0.5;
            if self.trial(mid)?.slope > 0. {
                high = mid
            } else {
                low = mid
            }
        }
        let width = (low + high) * 0.5;
        let trial = self.trial(width)?;
        if trial.area * trial.p_norm2.sqrt() <= 8. * self.sigma_scale {
            return Err(PeakRefusal::WeakSignal);
        }
        let kernel = Kernel::new(self.gaussian, width);
        let half_height = kernel.density(0.) * 0.5;
        let (mut low, mut high) = (0., self.half_span);
        for _ in 0..ITERATIONS {
            let mid = (low + high) * 0.5;
            if kernel.density(mid) < half_height {
                high = mid
            } else {
                low = mid
            }
        }
        let fwhm = low + high;
        if self.half_span < 1.5 * fwhm {
            return Err(PeakRefusal::Window);
        }
        if self.max_step > fwhm / 6. {
            return Err(PeakRefusal::Sampling);
        }
        self.diagnostics(width, fwhm, &trial, &kernel)
    }

    fn diagnostics(&self, width: f64, fwhm: f64, fit: &Trial, kernel: &Kernel) -> Fit<PeakWidth> {
        // Weighted mean centering already removed the baseline. Work in units
        // of fitted area so the two remaining Jacobian columns are p and dL.
        let (mut cross, mut d2, mut chi2) = (0., 0., 0.);
        for q in &self.points {
            let p = q.p - fit.mean_p;
            let d = q.dl - fit.mean_dl;
            cross += q.weight * p * d;
            d2 += q.weight * d * d;
            chi2 += q.weight * ((fit.area * p - q.centered_y) / self.sigma_scale).powi(2);
        }
        let dof = (self.points.len() - 3) as f64;
        if !chi2.is_finite() {
            return Err(PeakRefusal::Numeric);
        }
        // Conservative lack-of-fit guard for known independent Gaussian errors;
        // not an exact p-value for this nonlinear fit.
        let tail = 1e6_f64.ln();
        if chi2 > dof + 2. * (dof * tail).sqrt() + 2. * tail {
            return Err(PeakRefusal::ModelMismatch);
        }
        // Conditional Gauss-Newton variance: project out the area derivative.
        // For dL/d(G^2), differentiate the full stationary equations including
        // residual terms, not just the unrefitted raw profile.
        let (mut projected, mut h12, mut h22) = (0., cross, d2);
        let (mut rhs1, mut rhs2) = (0., 0.);
        for q in &self.points {
            let p = q.p - fit.mean_p;
            let d = q.dl - fit.mean_dl;
            let e = p - q.centered_y / fit.area;
            let (ll, dg, lg) = kernel.curvature(q.offset);
            projected += q.weight * (d - p * cross / fit.p_norm2).powi(2);
            h12 += q.weight * e * d;
            h22 += q.weight * e * ll;
            rhs1 += q.weight * (p + e) * dg;
            rhs2 += q.weight * (d * dg + e * lg);
        }
        let curvature = h22 - h12 * h12 / fit.p_norm2;
        if !d2.is_normal() || projected <= 1e-8 * d2 || curvature <= 1e-8 * d2 {
            return Err(PeakRefusal::IllConditioned);
        }
        let sigma_l = self.sigma_scale / fit.area / projected.sqrt();
        let sensitivity = -(rhs2 - h12 * rhs1 / fit.p_norm2) / curvature;
        let background = self.mean_y - fit.area * fit.mean_p;
        if !sigma_l.powi(2).is_normal() || !sensitivity.is_finite() || !background.is_finite() {
            return Err(PeakRefusal::Numeric);
        }
        if width <= 3. * sigma_l {
            return Err(PeakRefusal::Unresolved);
        }
        Ok(PeakWidth {
            lorentz_fwhm_deg: width,
            conditional_variance_deg2: sigma_l.powi(2),
            d_lorentz_d_gaussian_square: sensitivity,
            area: fit.area,
            background,
            voigt_fwhm_deg: fwhm,
            reduced_chi_square: chi2 / dof,
        })
    }
}

/// Estimate a resolved Lorentzian specimen FWHM of one reviewed isolated peak.
/// x and center_deg are 2theta in degrees. sigma is the known positive
/// standard deviation per observation (not weights). gaussian_fwhm_deg is
/// the calibrated instrumental Gaussian FWHM, never the total measured width.
/// A passed fit is conditional: the caller must check shared noise, isolation,
/// scope, and resolution again after propagating calibration uncertainty.
pub fn measure_peak(
    x: &[f64],
    y: &[f64],
    sigma: &[f64],
    center_deg: f64,
    gaussian_fwhm_deg: f64,
) -> Result<PeakWidth, PeakRefusal> {
    Window::prepare(x, y, sigma, center_deg, gaussian_fwhm_deg)?.solve()
}

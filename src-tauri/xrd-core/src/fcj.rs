//! Physical finite rectangular sample/slit axial divergence (FCJ).
//! Parallel axial incidence; fixed explicit geometry, not a full optics model.
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum GeometryModel {
    ParallelRectangular,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Geometry {
    pub model: GeometryModel,
    #[serde(
        deserialize_with = "crate::wire::float",
        serialize_with = "crate::wire::write_float"
    )]
    pub radius_mm: f64,
    /// Full illuminated axial height, not the specimen's total physical length.
    #[serde(
        deserialize_with = "crate::wire::float",
        serialize_with = "crate::wire::write_float"
    )]
    pub sample_height_mm: f64,
    /// Full receiving aperture height.
    #[serde(
        deserialize_with = "crate::wire::float",
        serialize_with = "crate::wire::write_float"
    )]
    pub detector_height_mm: f64,
}
pub const MAX_AXIAL_RATIO_SUM: f64 = 0.05;
pub const MAX_RESOLUTION_RATIO: f64 = 64.;

impl Geometry {
    pub fn ratios(self) -> Result<(f64, f64)> {
        ensure!(
            self.radius_mm.is_finite()
                && self.radius_mm > 0.
                && self.sample_height_mm.is_finite()
                && self.sample_height_mm >= 0.
                && self.detector_height_mm.is_finite()
                && self.detector_height_mm >= 0.,
            "XRD_FCJ_GEOMETRY"
        );
        let s = (self.sample_height_mm / self.radius_mm) * 0.5;
        let h = (self.detector_height_mm / self.radius_mm) * 0.5;
        ensure!(
            s.is_finite() && h.is_finite() && s + h <= MAX_AXIAL_RATIO_SUM,
            "XRD_FCJ_GEOMETRY"
        );
        Ok((s, h))
    }
}

/// Conservative domain proof across all candidate cells, wavelengths, zero
/// shifts and retained neighbor reflections. For direct matrixA, ||A||₂<=||A||F
/// and ||A^-T h||>=||h||/||A||F, independent of cell-angle variations.
pub(crate) fn validate_search(phases: &[crate::crystal::Phase], s: &crate::Settings) -> Result<()> {
    if s.profile_model != Some(crate::profile::ProfileModel::FcjVoigt) {
        return Ok(());
    }
    let (a, b) = s
        .fcj_geometry
        .ok_or_else(|| anyhow::anyhow!("XRD_FCJ_GEOMETRY"))?
        .ratios()?;
    let total = a + b;
    if total == 0. {
        return Ok(());
    }
    // At tangency the largest possible aberration is atan(B). The shared
    // specimen width floor therefore covers rho<64 for EVERY native candidate.
    ensure!(
        MAX_AXIAL_RATIO_SUM.atan().to_degrees() / crate::profile::MIN_SPECIMEN_WIDTH_DEG
            < MAX_RESOLUTION_RATIO,
        "XRD_FCJ_RESOLUTION"
    );
    let mut waves = vec![s.wavelength];
    if let Some(w) = s.wavelength2.filter(|_| s.ratio > 0.) {
        waves.push(w);
    }
    for phase in phases {
        let length_max = (phase.base.a.powi(2) + phase.base.b.powi(2) + phase.base.c.powi(2))
            .sqrt()
            * (1. + s.cell_range);
        let norm_min = phase
            .lines
            .iter()
            .map(|line| line.hkl.norm())
            .fold(f64::INFINITY, f64::min);
        for &wave in &waves {
            let sine = wave * norm_min / length_max / 2.;
            if sine >= 0.999 {
                continue;
            }
            let lower = (2. * sine.max(0.006).asin())
                .to_degrees()
                .max(s.min_angle - 10. - s.zero_range);
            let upper = (2. * 0.999_f64.asin())
                .to_degrees()
                .min(s.max_angle + 10. + s.zero_range);
            if lower > upper {
                continue;
            }
            for bound in [lower, upper] {
                let (sn, cs) = bound.to_radians().sin_cos();
                ensure!(total * (cs / sn).abs() <= 1., "XRD_FCJ_DOMAIN");
            }
        }
    }
    Ok(())
}

fn legendre(n: usize, z: f64) -> (f64, f64) {
    let (mut a, mut b) = (1., z);
    for k in 2..=n {
        let c = ((2 * k - 1) as f64 * z * b - (k - 1) as f64 * a) / k as f64;
        a = b;
        b = c;
    }
    (b, n as f64 * (z * b - a) / (z * z - 1.))
}
fn rule(n: usize) -> &'static [(f64, f64)] {
    static RULES: [OnceLock<Vec<(f64, f64)>>; 7] = [const { OnceLock::new() }; 7];
    let index = match n {
        12 => 0,
        32 => 1,
        64 => 2,
        128 => 3,
        256 => 4,
        512 => 5,
        1024 => 6,
        _ => unreachable!(),
    };
    RULES[index].get_or_init(|| {
        let mut nodes = vec![(0., 0.); n];
        for i in 0..n / 2 {
            let mut z = (std::f64::consts::PI * (i as f64 + 0.75) / (n as f64 + 0.5)).cos();
            for _ in 0..32 {
                let (p, d) = legendre(n, z);
                let next = z - p / d;
                if (next - z).abs() < 2e-16 {
                    z = next;
                    break;
                }
                z = next;
            }
            let d = legendre(n, z).1;
            let weight = 1. / ((1. - z * z) * d * d);
            nodes[i] = ((1. - z) / 2., weight);
            nodes[n - 1 - i] = ((1. + z) / 2., weight);
        }
        nodes
    })
}

/// Stable a-b, avoiding cancellation in acos(cos(b)*sqrt(1+z²))-b.
fn angular_shift(sn: f64, cs: f64, z: f64, sin_a: f64) -> f64 {
    let r = (1. + z * z).sqrt();
    (-cs * z * z / (sin_a + sn * r)).atan2(cs * cs * r + sn * sin_a)
}

#[derive(Debug)]
pub struct Kernel {
    center: f64,
    gaussian: f64,
    lorentzian: f64,
    nodes: Vec<(f64, f64)>,
}
impl Kernel {
    pub fn new(bragg_deg: f64, zero_deg: f64, g: f64, l: f64, geometry: Geometry) -> Result<Self> {
        ensure!(
            bragg_deg.is_finite() && bragg_deg > 0. && bragg_deg < 180. && zero_deg.is_finite(),
            "XRD_FCJ_DOMAIN"
        );
        crate::profile::voigt(0., g, l)?;
        let (s, h) = geometry.ratios()?;
        let total = s + h;
        let mut result = Self {
            center: bragg_deg + zero_deg,
            gaussian: g,
            lorentzian: l,
            nodes: Vec::new(),
        };
        ensure!(result.center.is_finite(), "XRD_FCJ_DOMAIN");
        if total == 0. || bragg_deg == 90. {
            return Ok(result);
        }
        let (sn, cs) = bragg_deg.to_radians().sin_cos();
        let cot = cs.abs() / sn;
        ensure!(total * cot <= 1., "XRD_FCJ_DOMAIN");
        let upper = (total * cot).asin();
        let span = angular_shift(sn, cs, total, sn * upper.cos())
            .abs()
            .to_degrees();
        let rho = span / g.max(l);
        ensure!(
            rho.is_finite() && rho <= MAX_RESOLUTION_RATIO,
            "XRD_FCJ_RESOLUTION"
        );
        let n = if rho <= 0.25 {
            12
        } else if rho <= 1. {
            32
        } else {
            ((16. * rho).ceil() as usize).next_power_of_two().max(64)
        };
        let flat = (s - h).abs();
        let minor = s.min(h);
        let middle = (flat * cot).asin();
        for (lo, hi, sloping) in [(0., middle, false), (middle, upper, true)] {
            if hi <= lo {
                continue;
            }
            for &(t, w) in rule(n) {
                let u = lo + (hi - lo) * t;
                let z = u.sin() / cot;
                let overlap = if sloping {
                    (total - z) / (2. * minor)
                } else {
                    1.
                };
                // g dz = du/[|cos(b)|(1+z²)]. The common factor cancels;
                // division by upper conditions arbitrarily small apertures.
                let weight = (hi - lo) / upper * w * overlap / (1. + z * z);
                ensure!(weight.is_finite() && weight >= 0., "XRD_FCJ_GEOMETRY");
                result
                    .nodes
                    .push((angular_shift(sn, cs, z, sn * u.cos()).to_degrees(), weight));
            }
        }
        let norm: f64 = result.nodes.iter().map(|(_, w)| w).sum();
        ensure!(norm.is_finite() && norm > 0., "XRD_FCJ_GEOMETRY");
        for (_, w) in &mut result.nodes {
            *w /= norm;
        }
        Ok(result)
    }
    pub fn density(&self, x_deg: f64) -> Result<f64> {
        let offset = x_deg - self.center;
        if self.nodes.is_empty() {
            return crate::profile::voigt(offset, self.gaussian, self.lorentzian);
        }
        let mut value = 0.;
        for &(delta, weight) in &self.nodes {
            value +=
                weight * crate::profile::voigt(offset - delta, self.gaussian, self.lorentzian)?;
        }
        Ok(value)
    }
}

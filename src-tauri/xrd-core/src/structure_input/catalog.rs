//! Bounded enumeration of Bragg centers on an explicitly reviewed fixed cell.
//! Reflection inclusion uses the reciprocal metric, never an intensity cutoff.
use super::ExplicitStructure;
use crate::crystal::{
    Cell,
    factors::{MAX_HKLS, MAX_INDEX, reciprocal},
};
use anyhow::{Result, ensure};
use nalgebra::Vector3;
use sha2::{Digest, Sha256};

const MAX_BOX_CANDIDATES: usize = 2_000_000;
// Conservative numerical exclusion band for the factor evaluator's admitted
// metric conditioning (<=1e6). This is not experimental/angular uncertainty.
const EDGE_RELATIVE_Q2: f64 = 1e-7;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ReflectionCenter {
    pub hkl: [i32; 3],
    /// Inverse squared d-spacing in inverse square angstroms.
    pub q2: f64,
    pub two_theta_deg: f64,
}

#[derive(Clone, Debug)]
pub struct ReflectionCatalog {
    pub sha256: String,
    /// Lexicographic HKL order, includes both signs and possible extinctions.
    pub reflections: Vec<ReflectionCenter>,
}

impl ExplicitStructure {
    /// Enumerate all signed Bragg centers strictly between the specified
    /// angular edges. Refuse the entire request if a center lies in either
    /// numerical edge band or a resource cap would be crossed. This finite
    /// center support does not certify negligible tails outside the interval.
    /// No multiplicity, LP, intensities or instrument assumptions are inferred.
    pub fn reflection_catalog_v1(
        &self,
        source_sha256: &str,
        operation_sha256: &str,
        min_two_theta_deg: f64,
        max_two_theta_deg: f64,
        wavelength_a: f64,
    ) -> Result<ReflectionCatalog> {
        ensure!(
            source_sha256 == self.source_sha256() && operation_sha256 == self.operation_sha256(),
            "XRD_STRUCTURE_STALE"
        );
        ensure!(
            min_two_theta_deg >= 0.
                && min_two_theta_deg < max_two_theta_deg
                && max_two_theta_deg < 180.
                && wavelength_a.is_normal()
                && wavelength_a > 0.,
            "XRD_STRUCTURE_CATALOG_RANGE"
        );
        let q = |angle: f64| 2. * (0.5 * angle).to_radians().sin() / wavelength_a;
        let lo2 = q(min_two_theta_deg).powi(2);
        let hi2 = q(max_two_theta_deg).powi(2);
        let padded_hi2 = hi2 / (1. - EDGE_RELATIVE_Q2);
        ensure!(
            hi2.is_normal() && lo2 < hi2 && padded_hi2 < 16.,
            "XRD_STRUCTURE_CATALOG_SCATTERING_RANGE"
        );
        let c = &self.structure().cell;
        let cell = Cell::from_values([c.a, c.b, c.c, c.alpha, c.beta, c.gamma]);
        let metric = reciprocal(cell).map_err(|_| anyhow::anyhow!("XRD_STRUCTURE_CATALOG_CELL"))?;
        let mut bounds = [0; 3];
        let mut candidates = 1usize;
        for (bound, length) in bounds.iter_mut().zip([c.a, c.b, c.c]) {
            // h_i = e_i dot q_vec, hence |h_i| <= |e_i| sqrt(q2).
            // Expand before flooring so even high-edge ambiguity is visited.
            let upper = length * padded_hi2.sqrt();
            ensure!(
                upper.is_finite() && upper < f64::from(MAX_INDEX + 1),
                "XRD_STRUCTURE_CATALOG_INDEX_LIMIT"
            );
            *bound = upper.floor() as i32;
            candidates *= (2 * *bound + 1) as usize;
        }
        ensure!(
            candidates <= MAX_BOX_CANDIDATES,
            "XRD_STRUCTURE_CATALOG_BOX_LIMIT"
        );
        let edge =
            |value: f64, bound: f64| (value - bound).abs() <= EDGE_RELATIVE_Q2 * value.max(bound);
        let mut reflections = Vec::new();
        let [a, b, c] = bounds;
        for h in -a..=a {
            for k in -b..=b {
                for l in -c..=c {
                    let hkl = [h, k, l];
                    if hkl == [0; 3] {
                        continue;
                    }
                    let v = Vector3::from(hkl.map(f64::from));
                    let q2 = v.dot(&(metric * v));
                    ensure!(q2.is_finite() && q2 > 0., "XRD_STRUCTURE_CATALOG_CELL");
                    if q2 > padded_hi2 {
                        continue;
                    }
                    ensure!(
                        !edge(q2, lo2) && !edge(q2, hi2),
                        "XRD_STRUCTURE_CATALOG_AMBIGUOUS_EDGE: ({h},{k},{l})"
                    );
                    if q2 < lo2 || q2 > hi2 {
                        continue;
                    }
                    ensure!(
                        reflections.len() < MAX_HKLS,
                        "XRD_STRUCTURE_CATALOG_COUNT_LIMIT"
                    );
                    let sine = 0.5 * wavelength_a * q2.sqrt();
                    ensure!(sine > 0. && sine < 1., "XRD_STRUCTURE_CATALOG_RANGE");
                    reflections.push(ReflectionCenter {
                        hkl,
                        q2,
                        two_theta_deg: 2. * sine.asin().to_degrees(),
                    });
                }
            }
        }
        let mut digest = Sha256::new();
        if self.fixed_anisotropic_count() == 0 {
            digest.update(b"APIO-SIGNED-REFLECTION-CATALOG-1\0");
        } else {
            digest.update(b"APIO-FIXED-ADP-SIGNED-REFLECTION-CATALOG-1\0");
        }
        digest.update(source_sha256.as_bytes());
        digest.update(operation_sha256.as_bytes());
        for v in [min_two_theta_deg, max_two_theta_deg, wavelength_a] {
            digest.update(v.to_bits().to_le_bytes());
        }
        for r in &reflections {
            for i in r.hkl {
                digest.update(i.to_le_bytes());
            }
        }
        Ok(ReflectionCatalog {
            sha256: format!("{:x}", digest.finalize()),
            reflections,
        })
    }
}

//! Fixed multi-line numerical control, not a calibrated source or a fit.
use super::{ExplicitStructure, SiteEdit, structural_grid_sha256};
use crate::{
    lp_variation,
    structural_projection::v1::{
        Geometry, SignedLp, preflight, prepare_signed, project, project_with_lorentz,
    },
};
use anyhow::{Result, ensure};
use sha2::{Digest, Sha256};

const MAX_LINES: usize = 5;
const MAX_ALL_TERMS: usize = 8_000_000;

#[derive(Clone, Copy, Debug)]
pub struct SyntheticSpectrumLine<'a> {
    pub wavelength_a: f64,
    pub relative_weight: f64,
    pub catalog_sha256: &'a str,
}

pub struct SyntheticSpectrumRequest<'a> {
    pub source_sha256: &'a str,
    pub operation_sha256: &'a str,
    pub edits: &'a [SiteEdit],
    pub two_theta_deg: &'a [f64],
    pub center_bounds_deg: [f64; 2],
    /// Constant across the scan and all lines. Neither is an archive
    /// spectral width, sample broadening refinement or optics calibration.
    pub gaussian_fwhm_deg: f64,
    pub lorentzian_fwhm_deg: f64,
    pub lines: &'a [SyntheticSpectrumLine<'a>],
}

/// Experimental Lorentz FWHM linear in tan(theta) on a declared angular domain.
/// The low endpoint is the request's lorentzian_fwhm_deg, independent of the catalog interval.
#[derive(Clone, Copy, Debug)]
pub struct SyntheticAngularLorentzian {
    pub domain_two_theta_deg: [f64; 2],
    pub high_fwhm_deg: f64,
}

#[derive(Debug)]
pub struct SyntheticSpectrumProfile {
    request_sha256: String,
    signed_center_counts: Vec<usize>,
    normalized_weights: Vec<f64>,
    values: Vec<f64>,
}
impl SyntheticSpectrumProfile {
    pub fn request_sha256(&self) -> &str {
        &self.request_sha256
    }
    pub fn signed_center_counts(&self) -> &[usize] {
        &self.signed_center_counts
    }
    pub fn normalized_weights(&self) -> &[f64] {
        &self.normalized_weights
    }
    pub fn values(&self) -> &[f64] {
        &self.values
    }
}

impl ExplicitStructure {
    /// Sum finite angular-support profiles for independently cataloged
    /// wavelengths, under the synthetic unpolarized Bragg-area LP law.
    /// Normalize over the complete supplied spectrum including a line with
    /// no centers in support. No claim is made about tails outside support,
    /// actual source, intensity response, or a calibrated multi-line model.
    pub fn evaluate_synthetic_spectrum_v1(
        &self,
        r: SyntheticSpectrumRequest<'_>,
    ) -> Result<SyntheticSpectrumProfile> {
        self.evaluate_spectrum(r, MAX_ALL_TERMS, false, None)
            .map(|(profile, _, _)| profile)
    }

    /// Opt-in synthetic area-LP projection with a fixed Gaussian width and a
    /// Lorentz width evaluated at each Bragg center, never at the sampled rows.
    pub fn evaluate_synthetic_angular_spectrum_v1(
        &self,
        r: SyntheticSpectrumRequest<'_>,
        model: SyntheticAngularLorentzian,
    ) -> Result<SyntheticSpectrumProfile> {
        self.evaluate_spectrum(r, MAX_ALL_TERMS, false, Some(model))
            .map(|(profile, _, _)| profile)
    }

    pub(crate) fn evaluate_synthetic_spectrum_for_mixture(
        &self,
        r: SyntheticSpectrumRequest<'_>,
        remaining_terms: usize,
        angular: Option<SyntheticAngularLorentzian>,
    ) -> Result<(SyntheticSpectrumProfile, [f64; 2], usize)> {
        let (profile, mass_volume, terms) =
            self.evaluate_spectrum(r, remaining_terms.min(MAX_ALL_TERMS), true, angular)?;
        let mass_volume = mass_volume.ok_or_else(|| anyhow::anyhow!("XRD_STRUCTURE_PHASE_MASS"))?;
        Ok((profile, mass_volume, terms))
    }

    fn evaluate_spectrum(
        &self,
        r: SyntheticSpectrumRequest<'_>,
        max_terms: usize,
        bind_mass: bool,
        angular: Option<SyntheticAngularLorentzian>,
    ) -> Result<(SyntheticSpectrumProfile, Option<[f64; 2]>, usize)> {
        let ls = r.lines;
        ensure!(
            (1..=MAX_LINES).contains(&ls.len())
                && ls
                    .iter()
                    .enumerate()
                    .all(|(i, l)| (0.1..=5.).contains(&l.wavelength_a)
                        && l.relative_weight.is_normal()
                        && l.relative_weight > 0.
                        && ls[..i].iter().all(|p| p.wavelength_a != l.wavelength_a)),
            "XRD_STRUCTURE_SPECTRUM_LINE"
        );
        let peak = ls.iter().map(|l| l.relative_weight).fold(0., f64::max);
        let sum: f64 = ls.iter().map(|l| l.relative_weight / peak).sum();
        let normalized_weights = ls
            .iter()
            .map(|l| (l.relative_weight / peak) / sum)
            .collect::<Vec<_>>();
        ensure!(
            normalized_weights.iter().all(|v| v.is_normal() && *v > 0.),
            "XRD_STRUCTURE_SPECTRUM_WEIGHT"
        );
        let [lo, hi] = r.center_bounds_deg;
        let x = r.two_theta_deg;
        ensure!(
            lo >= 0.
                && lo < hi
                && hi < 180.
                && !x.is_empty()
                && x.len() <= crate::MAX_POINTS
                && x.iter().all(|&d| d > lo && d < hi),
            "XRD_STRUCTURE_SPECTRUM_GRID"
        );
        let angular_domain = angular
            .map(|m| {
                let [a, b] = m.domain_two_theta_deg;
                let [t0, t1] = m.domain_two_theta_deg.map(half_angle_tan);
                let l = r.lorentzian_fwhm_deg;
                let g = r.gaussian_fwhm_deg;
                ensure!(
                    a >= 0.
                        && a <= lo
                        && b >= hi
                        && b < 180.
                        && (t1 - t0).is_normal()
                        && g.is_finite()
                        && g >= 0.
                        && l.is_finite()
                        && l >= 0.
                        && m.high_fwhm_deg.is_finite()
                        && m.high_fwhm_deg >= 0.
                        && (g > 0. || (l > 0. && m.high_fwhm_deg > 0.))
                        && crate::profile::voigt(0., g, l).is_ok()
                        && crate::profile::voigt(0., g, m.high_fwhm_deg).is_ok(),
                    "XRD_STRUCTURE_SPECTRUM_ANGULAR"
                );
                Ok::<_, anyhow::Error>((m, t0, t1))
            })
            .transpose()?;
        let geometry = |wavelength_a| Geometry {
            wavelength_a,
            gaussian_fwhm_deg: r.gaussian_fwhm_deg,
            lorentzian_fwhm_deg: r.lorentzian_fwhm_deg,
        };
        let profile_error = |e| anyhow::anyhow!("XRD_STRUCTURE_SPECTRUM_PROFILE: {e:?}");
        let mut catalogs = Vec::with_capacity(ls.len());
        let mut terms = 0;
        for l in ls {
            let cat = self.reflection_catalog_v1(
                r.source_sha256,
                r.operation_sha256,
                lo,
                hi,
                l.wavelength_a,
            )?;
            ensure!(
                cat.sha256 == l.catalog_sha256,
                "XRD_STRUCTURE_SPECTRUM_STALE"
            );
            let n = cat.reflections.len();
            preflight(x, geometry(l.wavelength_a), n.max(1)).map_err(profile_error)?;
            let work = x
                .len()
                .checked_mul(n)
                .filter(|v| *v <= max_terms - terms)
                .ok_or_else(|| anyhow::anyhow!("XRD_STRUCTURE_SPECTRUM_WORK_LIMIT"))?;
            terms += work;
            catalogs.push(cat);
        }
        ensure!(terms > 0, "XRD_STRUCTURE_SPECTRUM_EMPTY");
        let candidate = self.prepare_candidate(r.source_sha256, r.operation_sha256, r.edits)?;

        let mass_volume = if bind_mass {
            let v = candidate.cell.volume();
            ensure!(v.is_normal() && v > 0., "XRD_STRUCTURE_PHASE_VOLUME");
            Some([candidate.cell_mass_u()?, v])
        } else {
            None
        };

        let mut hash = if angular.is_some() {
            Sha256::new_with_prefix(b"APIO-SYNTHETIC-ANGULAR-L-BB-LP-SPECTRUM-1\0")
        } else {
            Sha256::new_with_prefix(b"APIO-SYNTHETIC-FIXED-BB-LP-SPECTRUM-1\0")
        };
        hash.update(r.source_sha256.as_bytes());
        hash.update(r.operation_sha256.as_bytes());
        hash.update(structural_grid_sha256(x));
        for v in [lo, hi, r.gaussian_fwhm_deg, r.lorentzian_fwhm_deg] {
            put(&mut hash, v);
        }
        if let Some(model) = angular {
            for v in [
                model.domain_two_theta_deg[0],
                model.domain_two_theta_deg[1],
                model.high_fwhm_deg,
            ] {
                put(&mut hash, v);
            }
        }
        hash_edits(&mut hash, r.edits);
        count(&mut hash, ls.len());
        let mut values = vec![0.; x.len()];
        let mut signed_center_counts = Vec::with_capacity(ls.len());
        for ((line, cat), &w) in ls.iter().zip(catalogs).zip(&normalized_weights) {
            hash.update(cat.sha256.as_bytes());
            for v in [line.wavelength_a, line.relative_weight, w] {
                put(&mut hash, v);
            }
            let n = cat.reflections.len();
            signed_center_counts.push(n);
            count(&mut hash, n);
            if n == 0 {
                continue;
            }
            let mut corrections = Vec::with_capacity(n);
            let mut hkls = Vec::with_capacity(n);
            for rc in cat.reflections {
                let lp = lp_variation::coefficient(rc.two_theta_deg)?;
                for h in rc.hkl {
                    hash.update(h.to_le_bytes());
                }
                put(&mut hash, rc.two_theta_deg);
                put(&mut hash, lp);
                hkls.push(rc.hkl);
                corrections.push(SignedLp {
                    hkl: rc.hkl,
                    lorentz_polarization: lp,
                });
            }
            let factors = candidate.evaluate(&hkls)?;
            let sticks = prepare_signed(&factors, &corrections).map_err(profile_error)?;
            let g = geometry(line.wavelength_a);
            let profile = if let Some((m, t0, t1)) = angular_domain {
                let low = r.lorentzian_fwhm_deg;
                project_with_lorentz(x, g, &sticks, |center| {
                    if !(m.domain_two_theta_deg[0]..=m.domain_two_theta_deg[1]).contains(&center) {
                        return None;
                    }
                    if low == m.high_fwhm_deg {
                        return Some(low);
                    }
                    let t = (half_angle_tan(center) - t0) / (t1 - t0);
                    (0. ..=1.)
                        .contains(&t)
                        .then_some((1. - t) * low + t * m.high_fwhm_deg)
                })
            } else {
                project(x, g, &sticks)
            }
            .map_err(profile_error)?;
            for (v, c) in values.iter_mut().zip(profile) {
                *v += w * c;
            }
        }
        ensure!(
            values.iter().all(|v| v.is_finite() && *v >= 0.),
            "XRD_STRUCTURE_SPECTRUM_NUMERIC"
        );
        Ok((
            SyntheticSpectrumProfile {
                request_sha256: format!("{:x}", hash.finalize()),
                signed_center_counts,
                normalized_weights,
                values,
            },
            mass_volume,
            terms,
        ))
    }
}

fn half_angle_tan(a: f64) -> f64 {
    (0.5 * a).to_radians().tan()
}

fn put(hash: &mut Sha256, v: f64) {
    hash.update(v.to_bits().to_le_bytes());
}
fn count(hash: &mut Sha256, n: usize) {
    hash.update((n as u64).to_le_bytes());
}
fn hash_edits(hash: &mut Sha256, edits: &[SiteEdit]) {
    count(hash, edits.len());
    for e in edits {
        count(hash, e.site);
        match &e.offsets {
            Some(off) => {
                hash.update([1]);
                count(hash, off.len());
                for &v in off {
                    put(hash, v);
                }
            }
            None => hash.update([0]),
        }
        count(hash, e.occupants.len());
        for o in &e.occupants {
            count(hash, o.index);
            for value in [o.occupancy, o.b_iso_a2] {
                match value {
                    Some(v) => {
                        hash.update([1]);
                        put(hash, v);
                    }
                    None => hash.update([0]),
                }
            }
        }
    }
}

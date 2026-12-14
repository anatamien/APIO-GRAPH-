//! Conditional finite-shell diagnostic for the fixed, mono-line Voigt model.
//! It is neither an omitted-physics bound nor acceptance of a fit.
use super::{ExplicitStructure, FixedProfileGeometry, SignedReflection, SiteEdit};
use crate::structural_projection::v1::{Geometry, SignedLp, preflight, prepare_signed, project};
use anyhow::{Result, ensure};

#[derive(Clone, Copy, Debug)]
pub struct CenterSupport<'a> {
    pub min_deg: f64,
    pub max_deg: f64,
    pub sha256: &'a str,
}

pub struct CatalogTailRequest<'a> {
    pub source_sha256: &'a str,
    pub operation_sha256: &'a str,
    pub edits: &'a [SiteEdit],
    pub geometry: FixedProfileGeometry,
    pub analysis: CenterSupport<'a>,
    pub reference: CenterSupport<'a>,
    /// One shared ordered HKL/correction table, exactly the wider catalog.
    /// The caller is responsible for physical validity of these coefficients.
    pub reference_reflections: &'a [SignedReflection],
    pub two_theta_deg: &'a [f64],
    pub sigma: &'a [f64],
    pub held_out: &'a [bool],
    /// Positive scale, shared by both supports. It is not fitted in this call.
    pub fixed_scale: f64,
}

#[derive(Debug)]
pub struct StandardizedTail {
    pub points: usize,
    pub rms_sigma: f64,
    pub max_sigma: f64,
    /// Original zero-based grid row of the earliest strictly positive maximum.
    pub max_point_index: Option<usize>,
}

#[derive(Debug)]
pub struct CatalogTailAudit {
    pub analysis_catalog_sha256: String,
    pub reference_catalog_sha256: String,
    pub added_signed_centers: usize,
    pub all: StandardizedTail,
    pub train: StandardizedTail,
    pub held_out: StandardizedTail,
}

impl ExplicitStructure {
    /// Compare a strictly wider finite center support at the same candidate,
    /// scale, grid and LP. Return the signal due only to the added signed
    /// reflections, not residuals or a bound on centers beyond the reference.
    pub fn audit_catalog_tail_v1(
        &self,
        request: CatalogTailRequest<'_>,
    ) -> Result<CatalogTailAudit> {
        let a = request.analysis;
        let b = request.reference;
        ensure!(
            b.min_deg <= a.min_deg
                && b.max_deg >= a.max_deg
                && (b.min_deg < a.min_deg || b.max_deg > a.max_deg),
            "XRD_STRUCTURE_TAIL_SUPPORT"
        );
        let x = request.two_theta_deg;
        ensure!(
            x.len() == request.sigma.len()
                && x.len() == request.held_out.len()
                && x.len() <= crate::MAX_POINTS
                && request.sigma.iter().all(|s| s.is_finite() && *s > 0.)
                && request.held_out.contains(&true)
                && request.held_out.contains(&false)
                && x.iter().all(|&v| v > a.min_deg && v < a.max_deg),
            "XRD_STRUCTURE_TAIL_GRID"
        );
        ensure!(
            request.fixed_scale.is_finite() && request.fixed_scale > 0.,
            "XRD_STRUCTURE_TAIL_SCALE"
        );
        let calc = |support: CenterSupport<'_>| {
            self.reflection_catalog_v1(
                request.source_sha256,
                request.operation_sha256,
                support.min_deg,
                support.max_deg,
                request.geometry.wavelength_a,
            )
        };
        let narrow = calc(a)?;
        let wide = calc(b)?;
        ensure!(
            narrow.sha256 == a.sha256 && wide.sha256 == b.sha256,
            "XRD_STRUCTURE_TAIL_STALE"
        );
        let r = request.reference_reflections;
        ensure!(
            r.len() == wide.reflections.len()
                && wide.reflections.iter().zip(r).all(|(c, k)| {
                    c.hkl == k.hkl
                        && k.lorentz_polarization.is_finite()
                        && k.lorentz_polarization > 0.
                }),
            "XRD_STRUCTURE_TAIL_REFLECTIONS"
        );
        // Bound by the full reference work, including shared centers. No
        // unsupported interval can become a successful zero delta.
        let g = request.geometry;
        let geometry = Geometry {
            wavelength_a: g.wavelength_a,
            gaussian_fwhm_deg: g.gaussian_fwhm_deg,
            lorentzian_fwhm_deg: g.lorentzian_fwhm_deg,
        };
        preflight(x, geometry, r.len())
            .map_err(|why| anyhow::anyhow!("XRD_STRUCTURE_TAIL_PROFILE: {why:?}"))?;
        let hkls = r.iter().map(|k| k.hkl).collect::<Vec<_>>();
        let factors = self.compute_candidate(
            request.source_sha256,
            request.operation_sha256,
            request.edits,
            &hkls,
        )?;
        let corrections = r
            .iter()
            .map(|k| SignedLp {
                hkl: k.hkl,
                lorentz_polarization: k.lorentz_polarization,
            })
            .collect::<Vec<_>>();
        let sticks = prepare_signed(&factors, &corrections)
            .map_err(|why| anyhow::anyhow!("XRD_STRUCTURE_TAIL_PROFILE: {why:?}"))?;
        let mut common = narrow.reflections.iter().peekable();
        let added = r
            .iter()
            .zip(sticks)
            .filter_map(|(v, stick)| {
                if common.peek().is_some_and(|center| center.hkl == v.hkl) {
                    common.next();
                    None
                } else {
                    Some(stick)
                }
            })
            .collect::<Vec<_>>();
        ensure!(common.next().is_none(), "XRD_STRUCTURE_TAIL_SUPPORT");
        let delta = if added.is_empty() {
            vec![0.; x.len()]
        } else {
            // Sum the added nonnegative components directly. Subtraction of
            // two independently evaluated/reoptimized profiles can erase
            // small measurable tails and mixes scale with omitted signal.
            project(x, geometry, &added)
                .map_err(|why| anyhow::anyhow!("XRD_STRUCTURE_TAIL_PROFILE: {why:?}"))?
                .into_iter()
                .zip(request.sigma)
                .map(|(z, s)| {
                    let scaled = z * request.fixed_scale;
                    let weighted = scaled / s;
                    // Do not turn a positive computed tail into a false-zero
                    // diagnostic through arithmetic under/overflow.
                    if z != 0. && (!scaled.is_normal() || !weighted.is_normal()) {
                        f64::NAN
                    } else {
                        weighted
                    }
                })
                .collect()
        };

        ensure!(
            delta.iter().all(|v| v.is_finite()),
            "XRD_STRUCTURE_TAIL_NUMERIC"
        );
        Ok(CatalogTailAudit {
            analysis_catalog_sha256: narrow.sha256,
            reference_catalog_sha256: wide.sha256,
            added_signed_centers: added.len(),
            all: metrics(&delta, |_| true),
            train: metrics(&delta, |i| !request.held_out[i]),
            held_out: metrics(&delta, |i| request.held_out[i]),
        })
    }
}

fn metrics(delta: &[f64], admit: impl Fn(usize) -> bool) -> StandardizedTail {
    let mut max_sigma = 0.;
    let mut max_point_index = None;
    let mut points = 0;
    for (i, &v) in delta.iter().enumerate().filter(|(i, _)| admit(*i)) {
        points += 1;
        if v > max_sigma {
            max_sigma = v;
            max_point_index = Some(i);
        }
    }
    let rms_sigma = if max_sigma == 0. {
        0.
    } else {
        max_sigma
            * (delta
                .iter()
                .enumerate()
                .filter(|(i, _)| admit(*i))
                .map(|(_, v)| (v / max_sigma).powi(2))
                .sum::<f64>()
                / f64::from(points as u32))
            .sqrt()
    };
    StandardizedTail {
        points,
        rms_sigma,
        max_sigma,
        max_point_index,
    }
}

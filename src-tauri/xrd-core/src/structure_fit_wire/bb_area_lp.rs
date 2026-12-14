//! Opt-in synthetic fit. The outer identity binds the reviewed preview (including
//! its synthetic origin) to an unchanged, independently replayable catalog fit.
//! The caller never supplies LP factors or reflection identities.
use super::{CatalogBoundRequest, Parameter, Reflection, calculate_fixed_adp_catalog};
use crate::{structure_lp_wire, wire};
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    preview: structure_lp_wire::Request,
    preview_sha256: String,
    fit_data: FitData,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct FitData {
    #[serde(
        deserialize_with = "wire::floats",
        serialize_with = "wire::write_floats"
    )]
    intensity: Vec<f64>,
    #[serde(
        deserialize_with = "wire::floats",
        serialize_with = "wire::write_floats"
    )]
    fixed_background: Vec<f64>,
    #[serde(
        deserialize_with = "wire::floats",
        serialize_with = "wire::write_floats"
    )]
    sigma: Vec<f64>,
    parameters: Vec<Parameter>,
}

#[derive(Serialize)]
pub(crate) struct Report {
    version: u32,
    method: &'static str,
    request_sha256: String,
    preview: structure_lp_wire::Report,
    fit: super::Report,
}

pub(crate) fn calculate(request: Request, progress: impl FnMut(&'static str)) -> Result<Report> {
    let Request {
        preview: p,
        preview_sha256,
        fit_data,
    } = request;
    let n = p.x_deg.len();
    ensure!(
        (10..=crate::MAX_POINTS).contains(&n)
            && fit_data.intensity.len() == n
            && fit_data.fixed_background.len() == n
            && fit_data.sigma.len() == n
            && (1..=3).contains(&fit_data.parameters.len()),
        "XRD_LP_FIT_SHAPE"
    );
    // Generate the ordered rows while hashing the exact same table. Nothing
    // reaches the solver or emits progress unless the review still matches.
    let mut reflections = Vec::new();
    let preview = structure_lp_wire::evaluate(&p, |hkl, lorentz_polarization| {
        reflections.push(Reflection {
            hkl,
            lorentz_polarization,
        });
    })?;
    ensure!(preview.preview_sha256 == preview_sha256, "XRD_LP_FIT_STALE");
    let bound = CatalogBoundRequest {
        catalog: p.catalog,
        fit: super::Request {
            version: p.version,
            cif: p.cif,
            source_sha256: p.source_sha256,
            operation_sha256: p.operation_sha256,
            x_deg: p.x_deg,
            held_out: p.held_out,
            geometry: p.geometry,
            reflections,
            intensity: fit_data.intensity,
            fixed_background: fit_data.fixed_background,
            sigma: fit_data.sigma,
            parameters: fit_data.parameters,
        },
    };
    let fit = calculate_fixed_adp_catalog(bound, progress)?;
    // Fixed-length native hex digests, in this order. The inner fit identity
    // still pins the derived LP values, observations, split, and parameters.
    let mut digest = Sha256::new_with_prefix(b"APIO-SYNTHETIC-BB-AREA-LP-FIT-1\0");
    digest.update(preview.preview_sha256.as_bytes());
    digest.update(fit.request_sha256.as_bytes());
    Ok(Report {
        version: 1,
        method: "synthetic-fixed-adp-bb-area-lp-fit-v1",
        request_sha256: format!("{:x}", digest.finalize()),
        preview,
        fit,
    })
}

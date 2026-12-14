//! Text only, no destination. Recompute the exact reviewed scalar fit;
//! the caller supplies neither a result nor parameter estimates.
use super::{ThermalModel, with_bound_fit};
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    version: u32,
    fit: super::Request,
    fit_request_sha256: String,
}

#[derive(Serialize)]
pub(crate) struct Report {
    version: u32,
    method: &'static str,
    fit: super::Report,
    output_sha256: String,
    cif: String,
}

pub(crate) fn calculate(
    request: Request,
    mut progress: impl FnMut(&'static str),
) -> Result<Report> {
    ensure!(request.version == 1, "XRD_STRUCTURE_EXPORT_VERSION");
    let (fit, cif) = with_bound_fit(request.fit, ThermalModel::ScalarOnly, None, |fit| {
        ensure!(
            fit.request_sha256 == request.fit_request_sha256,
            "XRD_STRUCTURE_FIT_STALE"
        );
        progress("fit");
        fit.model.fit_and_export_cif_v1(fit.cif, fit.typed)
    })?;
    Ok(Report {
        version: 1,
        method: "fixed-profile-structure-fit-cif-v1",
        fit,
        output_sha256: format!("{:x}", Sha256::digest(&cif)),
        cif,
    })
}

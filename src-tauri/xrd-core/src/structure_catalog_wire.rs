//! Small reflection-support preview. No intensities or fitted data.
use crate::{structure_input::ExplicitStructure, wire};
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    version: u32,
    cif: String,
    source_sha256: String,
    operation_sha256: String,
    #[serde(deserialize_with = "wire::float", serialize_with = "wire::write_float")]
    min_two_theta_deg: f64,
    #[serde(deserialize_with = "wire::float", serialize_with = "wire::write_float")]
    max_two_theta_deg: f64,
    #[serde(deserialize_with = "wire::float", serialize_with = "wire::write_float")]
    wavelength_a: f64,
}

#[derive(Serialize)]
pub(crate) struct Report {
    version: u32,
    method: &'static str,
    source_sha256: String,
    operation_sha256: String,
    catalog_sha256: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    fixed_anisotropic_count: Option<usize>,
    #[serde(serialize_with = "wire::write_float")]
    min_two_theta_deg: f64,
    #[serde(serialize_with = "wire::write_float")]
    max_two_theta_deg: f64,
    #[serde(serialize_with = "wire::write_float")]
    wavelength_a: f64,
    signed_center_count: usize,
    center_span_deg: Option<[f64; 2]>,
}

pub(crate) fn summarize(request: Request) -> Result<Report> {
    summarize_with(request, ExplicitStructure::read)
}

pub(crate) fn summarize_fixed_adp(request: Request) -> Result<Report> {
    summarize_with(request, ExplicitStructure::read_with_fixed_adp_v1)
}

fn summarize_with(request: Request, read: fn(&str) -> Result<ExplicitStructure>) -> Result<Report> {
    ensure!(request.version == 1, "XRD_STRUCTURE_CATALOG_VERSION");
    let source = read(&request.cif)?;
    let count = source.fixed_anisotropic_count();
    let catalog = source.reflection_catalog_v1(
        &request.source_sha256,
        &request.operation_sha256,
        request.min_two_theta_deg,
        request.max_two_theta_deg,
        request.wavelength_a,
    )?;
    let center_span_deg = catalog.reflections.iter().map(|r| r.two_theta_deg).fold(
        None::<[f64; 2]>,
        |span, angle| match span {
            None => Some([angle, angle]),
            Some([lo, hi]) => Some([lo.min(angle), hi.max(angle)]),
        },
    );
    Ok(Report {
        version: 1,
        method: if count != 0 {
            "signed-bragg-center-catalog-fixed-adp-v1"
        } else {
            "signed-bragg-center-catalog-v1"
        },
        fixed_anisotropic_count: (count != 0).then_some(count),
        source_sha256: request.source_sha256,
        operation_sha256: request.operation_sha256,
        catalog_sha256: catalog.sha256,
        min_two_theta_deg: request.min_two_theta_deg,
        max_two_theta_deg: request.max_two_theta_deg,
        wavelength_a: request.wavelength_a,
        signed_center_count: catalog.reflections.len(),
        center_span_deg,
    })
}

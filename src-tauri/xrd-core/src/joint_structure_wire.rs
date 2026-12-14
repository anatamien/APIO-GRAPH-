//! Explicit private-worker entry point for the bounded two-phase pilot.
use crate::{
    structure_fit_wire::Geometry,
    structure_input::{
        CoordinateParameter, ExplicitStructure, FixedProfileGeometry, JointCoordinate, JointPhase,
        JointStructureReport, JointStructureRequest, SignedReflection, fit_joint_structure_v1,
    },
    wire,
};
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    version: u32,
    phases: [Phase; 2],
    #[serde(
        deserialize_with = "wire::floats",
        serialize_with = "wire::write_floats"
    )]
    x_deg: Vec<f64>,
    #[serde(
        deserialize_with = "wire::floats",
        serialize_with = "wire::write_floats"
    )]
    intensity: Vec<f64>,
    #[serde(
        deserialize_with = "wire::floats",
        serialize_with = "wire::write_floats"
    )]
    sigma: Vec<f64>,
    #[serde(
        deserialize_with = "wire::floats",
        serialize_with = "wire::write_floats"
    )]
    fixed_background: Vec<f64>,
    held_out: Vec<bool>,
    geometry: Geometry,
    coordinate: Coordinate,
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Phase {
    cif: String,
    source_sha256: String,
    operation_sha256: String,
    #[serde(deserialize_with = "wire::pair", serialize_with = "wire::write_pair")]
    dilation_bounds: [f64; 2],
    reflections: Vec<Reflection>,
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Reflection {
    hkl: [i32; 3],
    #[serde(deserialize_with = "wire::float", serialize_with = "wire::write_float")]
    lorentz_polarization: f64,
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Coordinate {
    phase: usize,
    site: usize,
    direction: usize,
    #[serde(deserialize_with = "wire::pair", serialize_with = "wire::write_pair")]
    bounds: [f64; 2],
}
#[derive(Serialize)]
pub(crate) struct Report {
    version: u32,
    method: &'static str,
    source_sha256: [String; 2],
    operation_sha256: [String; 2],
    request_sha256: String,
    result: JointStructureReport,
}
pub(crate) fn calculate(r: Request, mut progress: impl FnMut(&'static str)) -> Result<Report> {
    ensure!(r.version == 1, "XRD_JOINT_STRUCTURE_VERSION");
    ensure!(
        (20..=12000).contains(&r.x_deg.len())
            && r.phases.iter().all(|p| !p.reflections.is_empty()
                && p.reflections.len() <= 256
                && p.cif.len() <= 128 * 1024
                && p.source_sha256.len() == 64
                && p.operation_sha256.len() == 64),
        "XRD_JOINT_STRUCTURE_WIRE_LIMIT"
    );
    let request_sha256 = format!("{:x}", Sha256::digest(serde_json::to_vec(&r)?));
    progress("phases");
    let sources = [
        ExplicitStructure::read(&r.phases[0].cif)?,
        ExplicitStructure::read(&r.phases[1].cif)?,
    ];
    let refs: [Vec<SignedReflection>; 2] = std::array::from_fn(|i| {
        r.phases[i]
            .reflections
            .iter()
            .map(|p| SignedReflection {
                hkl: p.hkl,
                lorentz_polarization: p.lorentz_polarization,
            })
            .collect()
    });
    let phases = std::array::from_fn(|i| JointPhase {
        source: &sources[i],
        source_sha256: &r.phases[i].source_sha256,
        operation_sha256: &r.phases[i].operation_sha256,
        signed_reflections: &refs[i],
        dilation_bounds: r.phases[i].dilation_bounds,
    });
    let [lower, upper] = r.coordinate.bounds;
    progress("fit");
    let result = fit_joint_structure_v1(JointStructureRequest {
        phases,
        two_theta_deg: &r.x_deg,
        intensity: &r.intensity,
        sigma: &r.sigma,
        fixed_background: &r.fixed_background,
        held_out: &r.held_out,
        geometry: FixedProfileGeometry {
            wavelength_a: r.geometry.wavelength_a,
            gaussian_fwhm_deg: r.geometry.gaussian_fwhm_deg,
            lorentzian_fwhm_deg: r.geometry.lorentzian_fwhm_deg,
        },
        coordinate: JointCoordinate {
            phase: r.coordinate.phase,
            parameter: CoordinateParameter {
                site: r.coordinate.site,
                direction: r.coordinate.direction,
                lower,
                upper,
            },
        },
    })?;
    Ok(Report {
        version: 1,
        method: "joint-structure-pilot-v1",
        source_sha256: sources.each_ref().map(|s| s.source_sha256().into()),
        operation_sha256: sources.each_ref().map(|s| s.operation_sha256().into()),
        request_sha256,
        result,
    })
}

//! Versioned private-worker transport for the guarded local structural fit.
pub(crate) mod bb_area_lp;
pub(crate) mod export_cif;

use crate::{
    structure_input::{
        CoordinateFitReport, CoordinateParameter, ExplicitStructure, FixedProfileGeometry,
        FixedProfileRequest, SignedReflection, StructuralFitRequest, StructuralParameter,
    },
    wire,
};
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::{self, Write};

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    version: u32,
    cif: String,
    source_sha256: String,
    operation_sha256: String,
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
    reflections: Vec<Reflection>,
    parameters: Vec<Parameter>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct CatalogBoundRequest {
    fit: Request,
    catalog: CatalogBinding,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct CatalogBinding {
    #[serde(deserialize_with = "wire::float", serialize_with = "wire::write_float")]
    pub(crate) min_two_theta_deg: f64,
    #[serde(deserialize_with = "wire::float", serialize_with = "wire::write_float")]
    pub(crate) max_two_theta_deg: f64,
    pub(crate) catalog_sha256: String,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Geometry {
    #[serde(deserialize_with = "wire::float", serialize_with = "wire::write_float")]
    pub(crate) wavelength_a: f64,
    #[serde(deserialize_with = "wire::float", serialize_with = "wire::write_float")]
    pub(crate) gaussian_fwhm_deg: f64,
    #[serde(deserialize_with = "wire::float", serialize_with = "wire::write_float")]
    pub(crate) lorentzian_fwhm_deg: f64,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Reflection {
    hkl: [i32; 3],
    #[serde(deserialize_with = "wire::float", serialize_with = "wire::write_float")]
    lorentz_polarization: f64,
}

#[derive(Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
enum Parameter {
    Coordinate {
        site: usize,
        direction: usize,
        #[serde(deserialize_with = "wire::pair", serialize_with = "wire::write_pair")]
        bounds: [f64; 2],
    },
    OccupancyContrast {
        site: usize,
        from: usize,
        to: usize,
        #[serde(deserialize_with = "wire::pair", serialize_with = "wire::write_pair")]
        bounds: [f64; 2],
    },
    IsotropicDisplacement {
        site: usize,
        occupant: usize,
        #[serde(deserialize_with = "wire::pair", serialize_with = "wire::write_pair")]
        bounds: [f64; 2],
    },
}

impl Parameter {
    fn build(&self) -> StructuralParameter {
        match *self {
            Self::Coordinate {
                site,
                direction,
                bounds: [lower, upper],
            } => StructuralParameter::Coordinate(CoordinateParameter {
                site,
                direction,
                lower,
                upper,
            }),
            Self::OccupancyContrast {
                site,
                from,
                to,
                bounds: [lower, upper],
            } => StructuralParameter::OccupancyContrast {
                site,
                from,
                to,
                lower,
                upper,
            },
            Self::IsotropicDisplacement {
                site,
                occupant,
                bounds: [lower, upper],
            } => StructuralParameter::IsotropicDisplacement {
                site,
                occupant,
                lower,
                upper,
            },
        }
    }
}

#[derive(Serialize)]
pub(crate) struct Report {
    version: u32,
    method: &'static str,
    source_sha256: String,
    operation_sha256: String,
    request_sha256: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    fixed_anisotropic_count: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    catalog_sha256: Option<String>,
    result: CoordinateFitReport,
}

struct HashWriter(Sha256);

impl Write for HashWriter {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        self.0.update(data);
        Ok(data.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[derive(Clone, Copy)]
enum ThermalModel {
    ScalarOnly,
    FixedAnisotropic,
}

pub(crate) fn calculate(request: Request, progress: impl FnMut(&'static str)) -> Result<Report> {
    calculate_model(request, ThermalModel::ScalarOnly, None, progress)
}

pub(crate) fn calculate_fixed_adp(
    request: Request,
    progress: impl FnMut(&'static str),
) -> Result<Report> {
    calculate_model(request, ThermalModel::FixedAnisotropic, None, progress)
}

pub(crate) fn calculate_fixed_adp_catalog(
    request: CatalogBoundRequest,
    progress: impl FnMut(&'static str),
) -> Result<Report> {
    calculate_model(
        request.fit,
        ThermalModel::FixedAnisotropic,
        Some(request.catalog),
        progress,
    )
}

fn calculate_model(
    request: Request,
    thermal_model: ThermalModel,
    binding: Option<CatalogBinding>,
    mut progress: impl FnMut(&'static str),
) -> Result<Report> {
    let (report, ()) = with_bound_fit(request, thermal_model, binding, |fit| {
        progress("fit");
        Ok((fit.model.fit_structure_v1(fit.typed)?, ()))
    })?;
    Ok(report)
}

struct BoundFit<'a> {
    model: &'a ExplicitStructure,
    cif: &'a str,
    request_sha256: &'a str,
    typed: StructuralFitRequest<'a>,
}

// Keep the exact hash domain, typed parameters and input guards shared
// between an ordinary fit and any copy derived from replaying that fit.
fn with_bound_fit<T>(
    request: Request,
    thermal_model: ThermalModel,
    binding: Option<CatalogBinding>,
    run: impl FnOnce(BoundFit<'_>) -> Result<(CoordinateFitReport, T)>,
) -> Result<(Report, T)> {
    ensure!(request.version == 1, "XRD_STRUCTURE_FIT_VERSION");
    ensure!(
        request.x_deg.len() <= crate::MAX_POINTS
            && request.intensity.len() <= crate::MAX_POINTS
            && request.sigma.len() <= crate::MAX_POINTS
            && request.fixed_background.len() <= crate::MAX_POINTS
            && request.held_out.len() <= crate::MAX_POINTS
            && request.reflections.len() <= 65_536
            && (1..=3).contains(&request.parameters.len()),
        "XRD_STRUCTURE_FIT_INPUT_LIMIT"
    );
    let (model, mut method, mut digest_domain): (_, _, &[u8]) = match thermal_model {
        ThermalModel::ScalarOnly => (
            ExplicitStructure::read(&request.cif)?,
            "fixed-profile-structure-fit-v1",
            b"APIO-STRUCTURE-FIT-REQUEST-1\0",
        ),
        ThermalModel::FixedAnisotropic => (
            ExplicitStructure::read_with_fixed_adp_v1(&request.cif)?,
            "fixed-profile-structure-fit-adp-v1",
            b"APIO-STRUCTURE-FIXED-ADP-FIT-REQUEST-1\0",
        ),
    };
    let fixed_anisotropic_count = match thermal_model {
        ThermalModel::ScalarOnly => None,
        ThermalModel::FixedAnisotropic => Some(model.fixed_anisotropic_count()),
    };
    ensure!(
        model.source_sha256() == request.source_sha256
            && model.operation_sha256() == request.operation_sha256,
        "XRD_STRUCTURE_STALE"
    );
    if let Some(binding) = &binding {
        // The entire observation grid must lie inside the declared Bragg-center
        // support. This still does not bound omitted profile tails or validate LP.
        ensure!(
            !request.x_deg.is_empty()
                && request
                    .x_deg
                    .iter()
                    .all(|&x| binding.min_two_theta_deg < x && x < binding.max_two_theta_deg),
            "XRD_STRUCTURE_CATALOG_SCAN_SUPPORT"
        );
        let catalog = model.reflection_catalog_v1(
            &request.source_sha256,
            &request.operation_sha256,
            binding.min_two_theta_deg,
            binding.max_two_theta_deg,
            request.geometry.wavelength_a,
        )?;
        ensure!(
            catalog.sha256 == binding.catalog_sha256,
            "XRD_STRUCTURE_CATALOG_STALE"
        );
        ensure!(
            catalog.reflections.len() == request.reflections.len()
                && request
                    .reflections
                    .iter()
                    .zip(&catalog.reflections)
                    .all(|(a, b)| a.hkl == b.hkl),
            "XRD_STRUCTURE_CATALOG_HKL_MISMATCH"
        );
        method = "fixed-profile-structure-fit-adp-catalog-v1";
        digest_domain = b"APIO-STRUCTURE-FIXED-ADP-BOUND-FIT-REQUEST-1\0";
    }
    let mut digest = HashWriter(Sha256::new());
    digest.0.update(digest_domain);
    // All scientific scalars serialize as exact roundtrip decimal strings.
    // Includes holdouts and the original source, not just fitted row widths.
    if let Some(binding) = &binding {
        serde_json::to_writer(&mut digest, binding)?;
        digest.0.update([0]);
    }
    serde_json::to_writer(&mut digest, &request)?;
    let request_sha256 = format!("{:x}", digest.0.finalize());
    let reflections = request
        .reflections
        .iter()
        .map(|r| SignedReflection {
            hkl: r.hkl,
            lorentz_polarization: r.lorentz_polarization,
        })
        .collect::<Vec<_>>();
    let parameters = request
        .parameters
        .iter()
        .map(Parameter::build)
        .collect::<Vec<_>>();
    let typed = StructuralFitRequest {
        profile: FixedProfileRequest {
            source_sha256: &request.source_sha256,
            operation_sha256: &request.operation_sha256,
            edits: &[],
            two_theta_deg: &request.x_deg,
            geometry: FixedProfileGeometry {
                wavelength_a: request.geometry.wavelength_a,
                gaussian_fwhm_deg: request.geometry.gaussian_fwhm_deg,
                lorentzian_fwhm_deg: request.geometry.lorentzian_fwhm_deg,
            },
            signed_reflections: &reflections,
        },
        intensity: &request.intensity,
        fixed_background: &request.fixed_background,
        sigma: &request.sigma,
        held_out: &request.held_out,
        parameters: &parameters,
    };
    let (result, extra) = run(BoundFit {
        model: &model,
        cif: &request.cif,
        request_sha256: &request_sha256,
        typed,
    })?;
    let report = Report {
        version: 1,
        method,
        source_sha256: request.source_sha256,
        operation_sha256: request.operation_sha256,
        request_sha256,
        fixed_anisotropic_count,
        catalog_sha256: binding.map(|b| b.catalog_sha256),
        result,
    };
    Ok((report, extra))
}

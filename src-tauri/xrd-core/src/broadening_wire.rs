//! Versioned worker command for the isolated-line conditional calculation.
use crate::{
    broadening::{Nonnegative, Refusal, Size},
    broadening_profiles::{AssignedPeak, CalibratedScan, ProfileRefusal, estimate_from_profiles},
    calibration::{self, CalibrationRequest},
    isolated_profile::PeakWidth,
    wire,
};
use anyhow::{Context, Result, ensure};
use nalgebra::DMatrix;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct PeakInput {
    #[serde(deserialize_with = "wire::float", serialize_with = "wire::write_float")]
    center_deg: f64,
    #[serde(deserialize_with = "wire::pair", serialize_with = "wire::write_pair")]
    range_deg: [f64; 2],
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    version: u32,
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
    peaks: Vec<PeakInput>,
    held_out: Vec<usize>,
    phase_id: String,
    reviewed_isolated: bool,
    geometry: String,
    instrument: String,
    conditions: String,
    #[serde(
        deserialize_with = "wire::floats",
        serialize_with = "wire::write_floats"
    )]
    wavelengths_a: Vec<f64>,
    #[serde(deserialize_with = "wire::float", serialize_with = "wire::write_float")]
    zero_bound_deg: f64,
    calibration_source_sha256: String,
    #[serde(serialize_with = "calibration::write_wire_request")]
    calibration: CalibrationRequest,
}

#[derive(Serialize)]
pub struct PeakReport {
    pub center_deg: f64,
    pub range_deg: [f64; 2],
    #[serde(flatten)]
    pub fit: PeakWidth,
}

#[derive(Serialize)]
pub struct Report {
    pub version: u32,
    pub engine_version: &'static str,
    pub method: &'static str,
    pub phase_id: String,
    pub source_sha256: String,
    pub calibration_source_sha256: String,
    pub peaks: Vec<PeakReport>,
    pub held_out: Vec<usize>,
    pub size: Size,
    pub inverse_size_per_a: Nonnegative,
    pub strain: Nonnegative,
    pub conditional_covariance: [[f64; 2]; 2],
    pub calibration_covariance_deg2: Vec<Vec<f64>>,
    pub total_covariance_deg2: Vec<Vec<f64>>,
    pub held_covariance_deg2: Vec<Vec<f64>>,
    pub held_residual_deg: Vec<f64>,
    pub scaled_condition: f64,
    pub training_chi_square: f64,
    pub training_degrees_of_freedom: usize,
    pub max_held_z: f64,
    pub notes: Vec<&'static str>,
}

fn matrix_rows(mat: &DMatrix<f64>) -> Vec<Vec<f64>> {
    mat.row_iter()
        .map(|row| row.iter().copied().collect())
        .collect()
}

fn error(e: ProfileRefusal) -> anyhow::Error {
    match e {
        ProfileRefusal::SingleLineRequired => anyhow::anyhow!("XRD_BROADENING_SINGLE_LINE"),
        ProfileRefusal::Observations => anyhow::anyhow!("XRD_BROADENING_OBSERVATIONS"),
        ProfileRefusal::CalibrationCovariance => {
            anyhow::anyhow!("XRD_BROADENING_CALIBRATION_COVARIANCE")
        }
        ProfileRefusal::Window { index } => anyhow::anyhow!("XRD_BROADENING_WINDOW: {index}"),
        ProfileRefusal::Peak { index, reason } => {
            anyhow::anyhow!("XRD_BROADENING_PEAK: {index} {reason:?}")
        }
        ProfileRefusal::UnresolvedWidth { index } => {
            anyhow::anyhow!("XRD_BROADENING_WIDTH_UNRESOLVED: {index}")
        }
        ProfileRefusal::Model(reason) => {
            let code = match reason {
                Refusal::Calibration => "CALIBRATION",
                Refusal::Scope => "SCOPE",
                Refusal::Extrapolation => "EXTRAPOLATION",
                Refusal::Widths => "WIDTHS",
                Refusal::Split => "SPLIT",
                Refusal::Noise => "NOISE",
                Refusal::Unidentifiable => "UNIDENTIFIABLE",
                Refusal::Validation => "MODEL_VALIDATION",
                Refusal::Negative => "NEGATIVE",
                Refusal::Numeric => "NUMERIC",
            };
            anyhow::anyhow!("XRD_BROADENING_{code}")
        }
    }
}

pub fn calculate(request: Request, mut progress: impl FnMut(&str)) -> Result<Report> {
    ensure!(request.version == 1, "XRD_BROADENING_VERSION");
    ensure!(
        request.wavelengths_a.len() == 1,
        "XRD_BROADENING_SINGLE_LINE"
    );
    let n = request.x_deg.len();
    ensure!(
        (41..=crate::MAX_POINTS).contains(&n)
            && request.intensity.len() == n
            && request.sigma.len() == n,
        "XRD_BROADENING_OBSERVATIONS"
    );
    ensure!(
        (5..=512).contains(&request.peaks.len())
            && request.held_out.len() <= request.peaks.len()
            && request.phase_id.len() <= 128
            && request.instrument.len() <= 4000
            && request.conditions.len() <= 4000,
        "XRD_BROADENING_REQUEST_LIMIT"
    );
    // Never accept a client-computed calibration result or a claimed passed flag.
    progress("calibrate");
    let cal = calibration::calibrate(request.calibration.clone())
        .context("XRD_BROADENING_CALIBRATION")?;
    ensure!(
        cal.validation.passed && cal.validation.within_range,
        "XRD_BROADENING_CALIBRATION_UNCHECKED"
    );
    ensure!(
        cal.source_sha256 == request.calibration_source_sha256,
        "XRD_BROADENING_CALIBRATION_SOURCE"
    );
    let mut digest = Sha256::new();
    digest.update(b"APIO-XRD-BROADENING-RAW-SOURCE-1\0");
    digest.update(serde_json::to_vec(&request)?);
    let source_sha256 = format!("{:x}", digest.finalize());
    let windows: Vec<_> = request
        .peaks
        .iter()
        .map(|p| AssignedPeak {
            center_deg: p.center_deg,
            range_deg: p.range_deg,
        })
        .collect();
    let scan = CalibratedScan {
        x_deg: &request.x_deg,
        intensity: &request.intensity,
        sigma: &request.sigma,
        peaks: &windows,
        held_out: &request.held_out,
        phase_id: &request.phase_id,
        reviewed_isolated: request.reviewed_isolated,
        geometry: &request.geometry,
        instrument: &request.instrument,
        conditions: &request.conditions,
        wavelengths_a: &request.wavelengths_a,
        zero_bound_deg: request.zero_bound_deg,
    };
    progress("fit");
    let data = estimate_from_profiles(&scan, &cal).map_err(error)?;
    let result = data.estimate;
    Ok(Report {
        version: 1,
        engine_version: "apio-xrd-broadening-1",
        method: result.method,
        phase_id: result.phase_id,
        source_sha256,
        calibration_source_sha256: result.calibration_source_sha256,
        peaks: windows
            .into_iter()
            .zip(data.peaks)
            .map(|(p, fit)| PeakReport {
                center_deg: p.center_deg,
                range_deg: p.range_deg,
                fit,
            })
            .collect(),
        held_out: request.held_out,
        size: result.size,
        inverse_size_per_a: result.inverse_size_per_a,
        strain: result.strain,
        conditional_covariance: result.conditional_covariance,
        calibration_covariance_deg2: matrix_rows(&data.calibration_covariance_deg2),
        total_covariance_deg2: matrix_rows(&data.total_covariance_deg2),
        held_covariance_deg2: matrix_rows(&result.held_covariance_deg2),
        held_residual_deg: result.held_residual_deg,
        scaled_condition: result.scaled_condition,
        training_chi_square: result.training_chi_square,
        training_degrees_of_freedom: result.training_degrees_of_freedom,
        max_held_z: result.max_held_z,
        notes: result.notes,
    })
}

//! Conditional Gaussian Caglioti calibration from explicitly assigned widths.
//! This is not a raw-pattern/FPA fit or experimental instrument certification.
use crate::{profile, wire};
use anyhow::{Context, Result, ensure};
use nalgebra::{DMatrix, DVector};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashSet;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WidthObservation {
    pub id: String,
    #[serde(deserialize_with = "wire::float")]
    pub angle: f64,
    #[serde(deserialize_with = "wire::float")]
    pub value: f64,
    #[serde(default, deserialize_with = "wire::optional_float")]
    pub sigma: Option<f64>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CalibrationRequest {
    pub version: u32,
    pub observations: Vec<WidthObservation>,
    pub squared_input: bool,
    pub holdout_ids: Vec<String>,
    #[serde(deserialize_with = "wire::triple")]
    pub reference: [f64; 3],
    pub standard: String,
    pub reference_source: String,
    pub instrument: String,
    pub conditions: String,
    pub specimen_assumption: String,
    #[serde(deserialize_with = "wire::float")]
    pub wavelength: f64,
    pub geometry: String,
    #[serde(deserialize_with = "wire::float")]
    pub tolerance: f64,
}
#[derive(Clone, Debug, Serialize)]
pub struct CalibrationRow {
    pub id: String,
    pub angle: f64,
    pub role: &'static str,
    pub observed_squared: f64,
    pub reference_squared: f64,
    pub instrument_squared: f64,
    pub predicted_squared: f64,
    pub residual: f64,
    pub standardized: Option<f64>,
}
#[derive(Clone, Debug, Serialize)]
pub struct CalibrationValidation {
    pub kind: &'static str,
    pub relative_rms: f64,
    pub maximum_standardized: Option<f64>,
    pub within_range: bool,
    pub passed: bool,
}
#[derive(Clone, Debug, Serialize)]
pub struct CalibrationResult {
    pub version: u32,
    pub method: &'static str,
    pub engine_version: &'static str,
    pub request: CalibrationRequest,
    pub coefficients: [f64; 3],
    pub covariance: Option<[[f64; 3]; 3]>,
    pub covariance_model: &'static str,
    pub rank: usize,
    pub condition: f64,
    pub range: [f64; 2],
    pub training_count: usize,
    pub holdout_count: usize,
    pub training_sse: f64,
    pub degrees_of_freedom: usize,
    pub rows: Vec<CalibrationRow>,
    pub validation: CalibrationValidation,
    pub source_sha256: String,
    pub notes: Vec<String>,
}
struct Observation {
    angle: f64,
    y: f64,
    observed: f64,
    reference: f64,
    sigma: Option<f64>,
    train: bool,
    x: [f64; 3],
}
pub fn write_wire_request<S: serde::Serializer>(
    request: &CalibrationRequest,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    let mut value = serde_json::to_value(request).map_err(serde::ser::Error::custom)?;
    for (row, source) in value["observations"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .zip(&request.observations)
    {
        row["angle"] = source.angle.to_string().into();
        row["value"] = source.value.to_string().into();
        row["sigma"] = source
            .sigma
            .map(|s| serde_json::Value::String(s.to_string()))
            .unwrap_or(serde_json::Value::Null);
    }
    value["reference"] = request
        .reference
        .iter()
        .map(|v| serde_json::Value::String(v.to_string()))
        .collect();
    value["wavelength"] = request.wavelength.to_string().into();
    value["tolerance"] = request.tolerance.to_string().into();
    value.serialize(serializer)
}
pub fn validate(request: &CalibrationRequest) -> Result<()> {
    ensure!(request.version == 1, "XRD_CALIBRATION_VERSION");
    ensure!(
        request.geometry == "bragg-brentano-symmetric",
        "XRD_CALIBRATION_GEOMETRY"
    );
    ensure!(
        request.wavelength.is_finite()
            && (0.1..=5.).contains(&request.wavelength)
            && request.tolerance.is_finite()
            && request.tolerance > 0.
            && request.tolerance <= 1.,
        "XRD_CALIBRATION_PARAMETERS"
    );
    ensure!(
        [
            &request.standard,
            &request.reference_source,
            &request.instrument,
            &request.conditions
        ]
        .iter()
        .all(|s| !s.trim().is_empty() && s.chars().count() <= 1000),
        "XRD_CALIBRATION_METADATA"
    );
    ensure!(
        ["negligible", "specified"].contains(&request.specimen_assumption.as_str())
            && (request.specimen_assumption != "negligible" || request.reference == [0.; 3]),
        "XRD_CALIBRATION_REFERENCE"
    );
    let n = request.observations.len();
    ensure!((8..=512).contains(&n), "XRD_CALIBRATION_POINTS");
    let ids: HashSet<_> = request.observations.iter().map(|o| o.id.as_str()).collect();
    let held: HashSet<_> = request.holdout_ids.iter().map(String::as_str).collect();
    ensure!(
        ids.len() == n
            && request
                .observations
                .iter()
                .all(|o| !o.id.is_empty() && o.id.len() <= 128)
            && held.len() == request.holdout_ids.len()
            && held.iter().all(|id| ids.contains(id))
            && held.len() >= 2
            && n - held.len() >= 6,
        "XRD_CALIBRATION_SPLIT"
    );
    ensure!(
        request
            .observations
            .iter()
            .enumerate()
            .all(|(i, o)| o.angle.is_finite()
                && o.angle > 0.
                && o.angle <= 170.
                && (i == 0 || o.angle > request.observations[i - 1].angle)
                && o.value.is_finite()
                && o.value > 0.
                && o.sigma.is_none_or(|s| s.is_finite() && s > 0.)),
        "XRD_CALIBRATION_INPUT"
    );
    let known = request
        .observations
        .iter()
        .filter(|o| o.sigma.is_some())
        .count();
    ensure!(known == 0 || known == n, "XRD_CALIBRATION_SIGMA");
    profile::validate_caglioti(
        request.reference,
        [
            request.observations[0].angle,
            request.observations[n - 1].angle,
        ],
        false,
    )
    .map_err(|_| anyhow::anyhow!("XRD_CALIBRATION_REFERENCE"))?;
    Ok(())
}
pub fn calibrate(request: CalibrationRequest) -> Result<CalibrationResult> {
    validate(&request)?;
    let held: HashSet<_> = request.holdout_ids.iter().map(String::as_str).collect();
    let observations = request
        .observations
        .iter()
        .map(|o| -> Result<Observation> {
            ensure!(
                request.squared_input || o.sigma.is_none_or(|s| s / o.value <= 0.1),
                "XRD_CALIBRATION_SIGMA_APPROX"
            );
            let observed = if request.squared_input {
                o.value
            } else {
                o.value * o.value
            };
            let sigma = o.sigma.map(|s| {
                if request.squared_input {
                    s
                } else {
                    2. * o.value * s
                }
            });
            let reference = profile::caglioti_squared(request.reference, o.angle)?;
            let y = observed - reference;
            ensure!(
                observed.is_finite() && observed <= 400. && y > 0. && y.is_finite(),
                "XRD_CALIBRATION_WIDTH"
            );
            ensure!(
                sigma.is_none_or(|s| s.is_finite() && s > 0. && (s * s).is_finite() && s * s > 0.),
                "XRD_CALIBRATION_SIGMA"
            );
            let t = (o.angle.to_radians() / 2.).tan();
            Ok(Observation {
                angle: o.angle,
                y,
                observed,
                reference,
                sigma,
                train: !held.contains(o.id.as_str()),
                x: [t * t, t, 1.],
            })
        })
        .collect::<Result<Vec<_>>>()?;
    let train: Vec<_> = observations.iter().filter(|o| o.train).collect();
    let n = train.len();
    let known = train[0].sigma.is_some();
    let min_sigma = if known {
        train
            .iter()
            .map(|o| o.sigma.unwrap())
            .fold(f64::INFINITY, f64::min)
    } else {
        1.
    };
    let mut a = DMatrix::from_fn(n, 3, |i, j| {
        train[i].x[j]
            * if known {
                min_sigma / train[i].sigma.unwrap()
            } else {
                1.
            }
    });
    let b = DVector::from_iterator(
        n,
        train.iter().map(|o| {
            o.y * if known {
                min_sigma / o.sigma.unwrap()
            } else {
                1.
            }
        }),
    );
    let scales: [f64; 3] = std::array::from_fn(|j| a.column(j).norm());
    ensure!(
        scales.iter().all(|s| s.is_finite() && *s > 0.),
        "XRD_CALIBRATION_IDENTIFIABILITY"
    );
    for (j, scale) in scales.iter().enumerate() {
        a.column_mut(j).scale_mut(1. / scale);
    }
    let svd = nalgebra::linalg::SVD::try_new(a, true, true, 1e-15, 1000)
        .context("XRD_CALIBRATION_IDENTIFIABILITY")?;
    let singular = &svd.singular_values;
    let rank = singular
        .iter()
        .filter(|s| **s > singular[0] * 1e-12)
        .count();
    let condition = singular[0] / singular[2];
    ensure!(
        rank == 3 && condition.is_finite() && condition <= 1e8,
        "XRD_CALIBRATION_IDENTIFIABILITY"
    );
    let solved = svd
        .solve(&b, singular[0] * 1e-12)
        .map_err(|_| anyhow::anyhow!("XRD_CALIBRATION_IDENTIFIABILITY"))?;
    let coefficients = std::array::from_fn(|j| solved[j] / scales[j]);
    let range = [train[0].angle, train[n - 1].angle];
    profile::validate_caglioti(coefficients, range, true)
        .map_err(|_| anyhow::anyhow!("XRD_CALIBRATION_VARIANCE"))?;
    let predict = |x: [f64; 3]| coefficients.iter().zip(x).map(|(c, x)| c * x).sum::<f64>();
    let training_sse = train
        .iter()
        .map(|o| ((o.y - predict(o.x)) / o.sigma.unwrap_or(1.)).powi(2))
        .sum::<f64>();
    ensure!(training_sse.is_finite(), "XRD_CALIBRATION_NUMERIC");
    let factor = if known {
        min_sigma * min_sigma
    } else {
        training_sse / (n - 3) as f64
    };
    let vt = svd.v_t.as_ref().unwrap();
    let inverse = vt.transpose() * DMatrix::from_diagonal(&singular.map(|s| 1. / (s * s))) * vt;
    let covariance = if known || training_sse > train.iter().map(|o| o.y * o.y).sum::<f64>() * 1e-24
    {
        let c: [[f64; 3]; 3] = std::array::from_fn(|i| {
            std::array::from_fn(|j| inverse[(i, j)] / scales[i] / scales[j] * factor)
        });
        ensure!(
            c.iter().flatten().all(|v| v.is_finite()) && (0..3).all(|i| c[i][i] > 0.),
            "XRD_CALIBRATION_NUMERIC"
        );
        Some(c)
    } else {
        None
    };
    let rows: Vec<_> = request
        .observations
        .iter()
        .zip(&observations)
        .map(|(raw, o)| {
            let predicted_squared = predict(o.x);
            let residual = o.y - predicted_squared;
            let standardized = o.sigma.map(|sigma| {
                let variance = covariance
                    .map_or(0., |c| {
                        (0..3)
                            .flat_map(|i| (0..3).map(move |j| o.x[i] * c[i][j] * o.x[j]))
                            .sum::<f64>()
                    })
                    .max(0.);
                residual / (sigma * sigma + variance).sqrt()
            });
            CalibrationRow {
                id: raw.id.clone(),
                angle: o.angle,
                role: if o.train { "training" } else { "holdout" },
                observed_squared: o.observed,
                reference_squared: o.reference,
                instrument_squared: o.y,
                predicted_squared,
                residual,
                standardized,
            }
        })
        .collect();
    ensure!(
        rows.iter().all(|r| r.predicted_squared.is_finite()
            && r.residual.is_finite()
            && r.standardized.is_none_or(|v| v.is_finite())),
        "XRD_CALIBRATION_NUMERIC"
    );
    let validation_rows: Vec<_> = rows.iter().filter(|r| r.role == "holdout").collect();
    let relative_rms = (validation_rows
        .iter()
        .map(|r| (r.residual / r.instrument_squared).powi(2))
        .sum::<f64>()
        / validation_rows.len() as f64)
        .sqrt();
    let maximum_standardized = known.then(|| {
        validation_rows
            .iter()
            .map(|r| r.standardized.unwrap().abs())
            .fold(0., f64::max)
    });
    let within_range = validation_rows
        .iter()
        .all(|r| r.angle >= range[0] && r.angle <= range[1]);
    let validation = CalibrationValidation {
        kind: "held-out-widths",
        relative_rms,
        maximum_standardized,
        within_range,
        passed: within_range
            && relative_rms <= request.tolerance
            && maximum_standardized.is_none_or(|z| z <= 3.),
    };
    let mut digest = Sha256::new();
    digest.update(b"APIO-XRD-WIDTH-SOURCE-1\0");
    digest.update([u8::from(request.squared_input)]);
    for o in &request.observations {
        digest.update((o.id.len() as u32).to_le_bytes());
        digest.update(o.id.as_bytes());
        digest.update(o.angle.to_bits().to_le_bytes());
        digest.update(o.value.to_bits().to_le_bytes());
        digest.update([u8::from(o.sigma.is_some())]);
        if let Some(s) = o.sigma {
            digest.update(s.to_bits().to_le_bytes());
        }
    }
    let source_sha256 = format!("{:x}", digest.finalize());
    let covariance_model = if !known {
        "residual-estimate"
    } else if request.squared_input {
        "known-sigma-linear"
    } else {
        "delta-method"
    };
    let mut notes=vec!["Gaussian FWHM squared in degrees²; reference coefficients treated as fixed. This is a width-table model, not an experimental instrument certification or full Voigt/FPA calibration.".into()];
    if !known {
        notes.push("Uncertainties were not supplied. Covariance is conditional on equal independent squared-width errors and the fitted residual variance; zero residual does not establish zero experimental uncertainty.".into());
    }
    if !request.squared_input && known {
        notes.push(
            "FWHM uncertainty uses the first-order delta transform sigma(H²)=2H sigma(H).".into(),
        );
    }
    if !validation.passed {
        notes.push("Held-out-width adequacy check failed or used angles outside the training domain. Do not apply this model as a checked instrument function.".into());
    }
    Ok(CalibrationResult {
        version: 1,
        method: "gaussian-caglioti-v1",
        engine_version: "apio-xrd-calibration-1",
        request,
        coefficients,
        covariance,
        covariance_model,
        rank,
        condition,
        range,
        training_count: n,
        holdout_count: validation_rows.len(),
        training_sse,
        degrees_of_freedom: n - 3,
        rows,
        validation,
        source_sha256,
        notes,
    })
}

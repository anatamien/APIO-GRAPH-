use apio_xrd::calibration::{CalibrationRequest, WidthObservation, calibrate};

fn request() -> CalibrationRequest {
    let coeff = [0.012, -0.009, 0.008];
    let reference = [0.002, 0., 0.001];
    let observations = [15., 25., 35., 40., 60., 80., 90., 100., 120., 130., 140.]
        .into_iter()
        .enumerate()
        .map(|(i, a): (usize, f64)| {
            let t = (a.to_radians() / 2.).tan();
            WidthObservation {
                id: format!("row-{i}"),
                angle: a,
                value: (coeff[0] + reference[0]) * t * t
                    + (coeff[1] + reference[1]) * t
                    + coeff[2]
                    + reference[2],
                sigma: Some(5e-5),
            }
        })
        .collect();
    CalibrationRequest {
        version: 1,
        observations,
        squared_input: true,
        holdout_ids: vec!["row-2".into(), "row-6".into(), "row-9".into()],
        reference,
        standard: "Independent hypothetical Gaussian standard".into(),
        reference_source: "Analytic fixture, not a certified experiment".into(),
        instrument: "Synthetic instrument".into(),
        conditions: "Fixed synthetic conditions".into(),
        specimen_assumption: "specified".into(),
        wavelength: 1.5406,
        geometry: "bragg-brentano-symmetric".into(),
        tolerance: 0.05,
    }
}

#[test]
fn recovers_gaussian_instrument_after_reference_subtraction_and_preserves_input() {
    let r = request();
    let before = serde_json::to_value(&r).unwrap();
    let fitted = calibrate(r).unwrap();
    for (a, b) in fitted.coefficients.into_iter().zip([0.012, -0.009, 0.008]) {
        assert!((a - b).abs() < 1e-12);
    }
    assert_eq!(fitted.rank, 3);
    assert_eq!(fitted.training_count, 8);
    assert_eq!(fitted.holdout_count, 3);
    assert_eq!(fitted.range, [15., 140.]);
    assert!(fitted.validation.passed);
    assert_eq!(serde_json::to_value(&fitted.request).unwrap(), before);
    assert_eq!(fitted.source_sha256.len(), 64);
    assert!(
        serde_json::to_value(&fitted).unwrap()["request"]["wavelength"].is_number(),
        "stored results must keep numeric fields, not wire-only decimal strings"
    );
    let covariance = fitted.covariance.unwrap();
    for (i, row) in covariance.iter().enumerate() {
        assert!(row[i] > 0.);
        for (j, v) in row.iter().enumerate() {
            assert!((v - covariance[j][i]).abs() < 1e-15);
        }
    }
}

#[test]
fn held_out_values_cannot_change_training_solution_or_covariance() {
    let before = calibrate(request()).unwrap();
    let mut r = request();
    for o in &mut r.observations {
        if r.holdout_ids.contains(&o.id) {
            o.value += 0.01;
        }
    }
    let after = calibrate(r).unwrap();
    assert_eq!(before.coefficients, after.coefficients);
    assert_eq!(before.covariance, after.covariance);
    assert_eq!(before.training_sse, after.training_sse);
    assert!(!after.validation.passed);
    assert_ne!(before.source_sha256, after.source_sha256);
}

#[test]
fn fwhm_input_and_explicit_noise_transform_match_squared_width_calibration() {
    let squared = calibrate(request()).unwrap();
    let mut r = request();
    r.squared_input = false;
    for o in &mut r.observations {
        o.value = o.value.sqrt();
        o.sigma = Some(o.sigma.unwrap() / (2. * o.value));
    }
    let fitted = calibrate(r).unwrap();
    for (a, b) in fitted.coefficients.into_iter().zip(squared.coefficients) {
        assert!((a - b).abs() < 1e-12);
    }
    assert_eq!(fitted.covariance_model, "delta-method");
    assert!(fitted.validation.passed);
}

#[test]
fn rejects_deficient_or_unphysical_calibrations_instead_of_clipping() {
    let mut r = request();
    for (i, o) in r.observations.iter_mut().enumerate() {
        o.angle = 30. + i as f64 * 1e-6;
    }
    assert!(
        calibrate(r)
            .unwrap_err()
            .to_string()
            .contains("XRD_CALIBRATION_IDENTIFIABILITY")
    );
    let mut r = request();
    r.observations[0].sigma = None;
    assert!(calibrate(r).is_err());
    let mut r = request();
    r.observations[0].value = f64::MAX;
    assert!(calibrate(r).is_err());
    let mut r = request();
    r.holdout_ids = vec!["unknown".into(), "row-2".into()];
    assert!(calibrate(r).is_err());
    let mut r = request();
    r.geometry = "capillary".into();
    assert!(calibrate(r).is_err());
    let mut r = request();
    r.reference = [0., 0., 0.];
    r.observations = [20., 25., 30., 40., 120., 130., 135., 140.]
        .into_iter()
        .enumerate()
        .map(|(i, a): (usize, f64)| {
            let t = (a.to_radians() / 2.).tan();
            WidthObservation {
                id: format!("r-{i}"),
                angle: a,
                value: t * t - 2. * t + 0.99,
                sigma: None,
            }
        })
        .collect();
    r.holdout_ids = vec!["r-1".into(), "r-6".into()];
    assert!(
        calibrate(r)
            .unwrap_err()
            .to_string()
            .contains("XRD_CALIBRATION_VARIANCE")
    );
}

#[test]
fn calibration_worker_uses_precise_wire_but_plain_numeric_saved_records() {
    let request = request();
    let worker = serde_json::json!({"action":"calibrate-widths","request":request});
    let typed: apio_xrd::WorkerRequest = serde_json::from_value(worker).unwrap();
    let encoded = serde_json::to_value(&typed).unwrap();
    assert!(encoded["request"]["observations"][0]["angle"].is_string());
    let again: apio_xrd::WorkerRequest = serde_json::from_value(encoded).unwrap();
    match again {
        apio_xrd::WorkerRequest::CalibrateWidths { request } => {
            let result = calibrate(request).unwrap();
            assert!(
                serde_json::to_value(result).unwrap()["request"]["observations"][0]["value"]
                    .is_number()
            );
        }
        _ => panic!("wrong action"),
    }
}

#[test]
fn large_relative_fwhm_errors_are_not_presented_as_a_valid_linear_delta_model() {
    let mut r = request();
    r.squared_input = false;
    for o in &mut r.observations {
        o.value = o.value.sqrt();
        o.sigma = Some(o.value * 0.4);
    }
    assert!(calibrate(r).is_err());
}

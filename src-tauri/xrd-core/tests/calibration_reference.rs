use apio_xrd::calibration::{CalibrationRequest, WidthObservation, calibrate};
use serde_json::Value;
fn references() -> Value {
    serde_json::from_str(include_str!(
        "../../../tests/fixtures/calibration-profile-references.json"
    ))
    .unwrap()
}
fn triple(v: &Value) -> [f64; 3] {
    std::array::from_fn(|i| v[i].as_f64().unwrap())
}
fn request(case: &Value) -> CalibrationRequest {
    let known = case["covariance_model"]
        .as_str()
        .unwrap()
        .starts_with("known");
    let mut observations: Vec<_> = case["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| WidthObservation {
            id: r["id"].as_str().unwrap().into(),
            angle: r["angle_deg"].as_f64().unwrap(),
            value: r["value"].as_f64().unwrap(),
            sigma: if known { r["sigma"].as_f64() } else { None },
        })
        .collect();
    observations.sort_by(|a, b| a.angle.total_cmp(&b.angle));
    CalibrationRequest {
        version: 1,
        observations,
        squared_input: case["squared_input"].as_bool().unwrap(),
        holdout_ids: case["rows"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|r| r["holdout"] == true)
            .map(|r| r["id"].as_str().unwrap().into())
            .collect(),
        reference: triple(&case["reference_coefficients_deg2"]),
        standard: "Independent mathematical reference".into(),
        reference_source: "80-digit mpmath and independent SciPy pivoted QR".into(),
        instrument: "Hypothetical instrument".into(),
        conditions: "Synthetic fixed conditions".into(),
        specimen_assumption: "specified".into(),
        wavelength: 1.5406,
        geometry: "bragg-brentano-symmetric".into(),
        tolerance: 0.05,
    }
}
fn close(a: f64, b: f64, absolute: f64, relative: f64) {
    assert!(
        (a - b).abs() <= absolute + relative * b.abs(),
        "{a} differs from independent {b}"
    );
}
#[test]
fn physical_coefficients_covariance_and_holdout_predictions_match_independent_references() {
    let data = references();
    for name in [
        "noise_free_squared_width_case",
        "known_sigma_squared_width_case",
        "fwhm_delta_error_case",
        "unknown_sigma_residual_variance_case",
    ] {
        let case = &data[name];
        let fitted = calibrate(request(case)).unwrap();
        for (a, b) in fitted
            .coefficients
            .into_iter()
            .zip(triple(&case["coefficients_deg2"]))
        {
            close(a, b, 2e-13, 2e-10);
        }
        let covariance = fitted.covariance.unwrap();
        for (i, row) in covariance.iter().enumerate() {
            for (j, v) in row.iter().enumerate() {
                close(
                    *v,
                    case["covariance_deg4"][i][j].as_f64().unwrap(),
                    2e-17,
                    3e-9,
                );
            }
        }
        for row in &fitted.rows {
            let expected = case["rows"]
                .as_array()
                .unwrap()
                .iter()
                .find(|r| r["id"].as_str() == Some(&row.id))
                .unwrap();
            close(
                row.predicted_squared,
                expected["predicted_instrument_width2"].as_f64().unwrap(),
                5e-14,
                0.,
            );
            close(
                row.residual,
                expected["residual_width2"].as_f64().unwrap(),
                5e-14,
                0.,
            );
            if let Some(z) = row.standardized {
                close(
                    z,
                    expected["z_prediction_aware"].as_f64().unwrap(),
                    2e-8,
                    0.,
                );
            }
        }
    }
    assert!(calibrate(request(&data["narrow_angle_deficient_case"])).is_err());
}
#[test]
fn one_thousand_independent_noise_inputs_preserve_conditional_covariance_coverage() {
    let data = references();
    let reference = &data["known_noise_repetitions"];
    let mut covered = [0usize; 3];
    let request = request(&data["known_sigma_squared_width_case"]);
    let training: Vec<_> = request
        .observations
        .iter()
        .enumerate()
        .filter(|(_, r)| !request.holdout_ids.contains(&r.id))
        .map(|(i, _)| i)
        .collect();
    for (draw, estimate) in reference["all_training_total_width2_deg2"]
        .as_array()
        .unwrap()
        .iter()
        .zip(
            reference["all_coefficient_estimates_deg2"]
                .as_array()
                .unwrap(),
        )
    {
        let mut r = request.clone();
        for (i, value) in training.iter().zip(draw.as_array().unwrap()) {
            r.observations[*i].value = value.as_f64().unwrap();
        }
        let result = calibrate(r).unwrap();
        for j in 0..3 {
            close(
                result.coefficients[j],
                estimate[j].as_f64().unwrap(),
                2e-13,
                2e-10,
            );
            let sigma = result.covariance.unwrap()[j][j].sqrt();
            if (result.coefficients[j] - [0.012, -0.009, 0.008][j]).abs()
                <= 1.959963984540054 * sigma
            {
                covered[j] += 1;
            }
        }
    }
    for (j, n) in covered.iter().enumerate() {
        assert_eq!(
            *n,
            reference["coverage_counts"][j].as_u64().unwrap() as usize
        );
        assert!((920..=980).contains(n));
    }
}
#[test]
fn profile_densities_and_tail_bounds_match_high_precision_area_references() {
    let data = references();
    for case in data["profile_primitives"]["cases"].as_array().unwrap() {
        let h = case["fwhm_deg"].as_f64().unwrap();
        let eta = case["lorentzian_area_fraction"].as_f64().unwrap();
        for row in case["densities"].as_array().unwrap() {
            let x = row["offset_deg"].as_f64().unwrap();
            for (actual, key) in [
                (apio_xrd::profile::gaussian(x, h).unwrap(), "gaussian"),
                (apio_xrd::profile::lorentzian(x, h).unwrap(), "lorentzian"),
                (
                    apio_xrd::profile::pseudo_voigt(x, h, eta).unwrap(),
                    "pseudo_voigt",
                ),
            ] {
                close(
                    actual,
                    row[key].as_str().unwrap().parse().unwrap(),
                    2e-14,
                    5e-13,
                );
            }
        }
        for row in case["tails"].as_array().unwrap() {
            let half = row["symmetric_half_range_deg"].as_f64().unwrap();
            let exact: f64 = row["pseudo_voigt_outside_mass"]
                .as_str()
                .unwrap()
                .parse()
                .unwrap();
            let bound = apio_xrd::profile::tail_bound(half, h, eta).unwrap();
            assert!(bound + 3e-14 >= exact);
        }
    }
}

use apio_xrd::{
    broadening::{Nonnegative, Refusal, Size, WidthSeries, estimate},
    calibration::{CalibrationRequest, CalibrationResult, WidthObservation, calibrate},
};
use nalgebra::DMatrix;
use serde_json::Value;

fn floats(s: &Value) -> Vec<f64> {
    s.as_array()
        .unwrap()
        .iter()
        .map(|x| x.as_f64().unwrap())
        .collect()
}
fn matrix(v: &Value) -> DMatrix<f64> {
    let rows = v.as_array().unwrap();
    DMatrix::from_fn(rows.len(), rows[0].as_array().unwrap().len(), |i, j| {
        v[i][j].as_f64().unwrap()
    })
}
fn calibration_source(case: &str) -> CalibrationRequest {
    let data: Value = serde_json::from_str(include_str!(
        "../../../tests/fixtures/calibration-profile-references.json"
    ))
    .unwrap();
    let test = &data[case];
    let mut observations: Vec<_> = test["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| WidthObservation {
            id: r["id"].as_str().unwrap().into(),
            angle: r["angle_deg"].as_f64().unwrap(),
            value: r["value"].as_f64().unwrap(),
            sigma: r["sigma"].as_f64(),
        })
        .collect();
    observations.sort_by(|a, b| a.angle.total_cmp(&b.angle));
    CalibrationRequest {
        version: 1,
        observations,
        squared_input: true,
        holdout_ids: test["rows"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|r| r["holdout"] == true)
            .map(|r| r["id"].as_str().unwrap().into())
            .collect(),
        reference: floats(&test["reference_coefficients_deg2"])
            .try_into()
            .unwrap(),
        standard: "Independent synthetic peaks".into(),
        reference_source: "SciPy and mpmath".into(),
        instrument: "Hypothetical fixed instrument".into(),
        conditions: "Synthetic fixed optics".into(),
        specimen_assumption: "specified".into(),
        wavelength: 1.5406,
        geometry: "bragg-brentano-symmetric".into(),
        tolerance: 0.05,
    }
}
fn source(case: &str) -> (WidthSeries, CalibrationResult, Value) {
    let data: Value = serde_json::from_str(include_str!(
        "../../../tests/fixtures/broadening-conditional-reference.json"
    ))
    .unwrap();
    let test = &data["cases"][case];
    let request = calibration_source(if case == "joint_noisy" {
        "known_sigma_squared_width_case"
    } else {
        "noise_free_squared_width_case"
    });
    let calibration = calibrate(request).unwrap();
    assert!(calibration.validation.passed);
    let series = WidthSeries {
        phase_id: "synthetic-phase".into(),
        reviewed_isolated: true,
        geometry: data["geometry"].as_str().unwrap().into(),
        instrument: calibration.request.instrument.clone(),
        conditions: calibration.request.conditions.clone(),
        wavelength_a: data["wavelength_a"].as_f64().unwrap(),
        calibration_source_sha256: calibration.source_sha256.clone(),
        window_deg: [26., 70.],
        zero_bound_deg: 0.15,
        two_theta_deg: floats(&data["centers_deg"]),
        lorentz_deg: floats(&test["recovered_lorentz_deg"]),
        covariance_deg2: matrix(&test["covariance_deg2"]),
        held_out: data["holdout_indices"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_u64().unwrap() as usize)
            .collect(),
    };
    (series, calibration, test["result"].clone())
}

#[test]
fn separates_conditional_estimates_and_propagates_correlated_noise_against_oracle() {
    for case in ["joint", "joint_noisy"] {
        let (series, calibration, oracle) = source(case);
        let got = estimate(&series, &calibration).unwrap();
        let Size::Interior {
            angstrom,
            interval95,
        } = got.size
        else {
            panic!("expect a resolved size")
        };
        let Nonnegative::Interior {
            value,
            interval95: eps_interval,
        } = got.strain
        else {
            panic!("expect a resolved strain")
        };
        assert_eq!(got.calibration_source_sha256, calibration.source_sha256);
        assert_eq!(got.phase_id, "synthetic-phase");
        assert!((angstrom - oracle["size_a"].as_f64().unwrap()).abs() < 1e-8);
        assert!((value - oracle["strain"].as_f64().unwrap()).abs() < 1e-12);
        assert!((interval95[0] - oracle["size_interval_a"][0].as_f64().unwrap()).abs() < 1e-8);
        assert!((interval95[1] - oracle["size_interval_a"][1].as_f64().unwrap()).abs() < 1e-8);
        assert!(
            (eps_interval[0] - oracle["conditional_95_low"][1].as_f64().unwrap()).abs() < 1e-12
        );
        let scale = 0.9 * series.wavelength_a;
        for i in 0..2 {
            for j in 0..2 {
                let expected = oracle["covariance"][i][j].as_f64().unwrap()
                    / ([scale, 1.][i] * [scale, 1.][j]);
                assert!((got.conditional_covariance[i][j] - expected).abs() < 2e-18);
            }
        }
        assert!(
            (&got.held_covariance_deg2 - matrix(&oracle["heldout_covariance_deg2"])).amax() < 2e-15
        );
        assert!((got.max_held_z - oracle["heldout_max_z"].as_f64().unwrap()).abs() < 1e-8);
    }
}

#[test]
fn width_series_must_use_checked_applicable_calibration_and_reviewed_assignments() {
    let (mut series, mut cal, _) = source("joint");
    cal.validation.passed = false;
    assert_eq!(estimate(&series, &cal).unwrap_err(), Refusal::Calibration);
    cal.validation.passed = true;
    series.window_deg = [20., 70.];
    assert_eq!(estimate(&series, &cal).unwrap_err(), Refusal::Extrapolation);
    series.window_deg = [26., 70.];
    series.conditions = "different optics".into();
    assert_eq!(estimate(&series, &cal).unwrap_err(), Refusal::Scope);
    series.conditions = cal.request.conditions.clone();
    series.calibration_source_sha256.clear();
    assert_eq!(estimate(&series, &cal).unwrap_err(), Refusal::Calibration);
    series.calibration_source_sha256 = cal.source_sha256.clone();
    series.reviewed_isolated = false;
    assert_eq!(estimate(&series, &cal).unwrap_err(), Refusal::Widths);
}

#[test]
fn ambiguous_family_gets_only_conditional_bounds_and_failed_holdout_is_refused() {
    let (series, cal, _) = source("size_only");
    assert!(
        matches!(estimate(&series,&cal).unwrap().strain,Nonnegative::UpperOnly{upper95_nominal} if upper95_nominal>0.)
    );
    let (series, cal, _) = source("strain_only");
    assert!(
        matches!(estimate(&series,&cal).unwrap().size,Size::LowerOnly{lower95_nominal} if lower95_nominal.is_finite())
    );
    let (mut series, cal, _) = source("joint");
    let before = estimate(&series, &cal).unwrap();
    series.lorentz_deg[series.held_out[0]] += 1e-5;
    let after = estimate(&series, &cal).unwrap();
    assert_eq!(before.conditional_covariance, after.conditional_covariance);
    assert_eq!(before.size, after.size);
    series.lorentz_deg[series.held_out[0]] += 0.1;
    assert_eq!(estimate(&series, &cal).unwrap_err(), Refusal::Validation);
}

#[test]
fn rejects_missing_noise_and_nonidentifiable_geometries() {
    let (mut series, cal, _) = source("joint");
    let original = series.clone();
    series.two_theta_deg = (0..10).map(|k| 45. + k as f64 * 1e-5).collect();
    assert_eq!(
        estimate(&series, &cal).unwrap_err(),
        Refusal::Unidentifiable
    );
    series = original.clone();
    series.held_out = vec![0, 2];
    assert_eq!(estimate(&series, &cal).unwrap_err(), Refusal::Split);
    series = original.clone();
    series.covariance_deg2[(6, 2)] = 1.;
    assert_eq!(estimate(&series, &cal).unwrap_err(), Refusal::Noise);
    series = original.clone();
    series.lorentz_deg[3] = -1.;
    assert_eq!(estimate(&series, &cal).unwrap_err(), Refusal::Widths);
    series = original;
    let mut unweighted = calibration_source("noise_free_squared_width_case");
    for o in &mut unweighted.observations {
        o.sigma = None;
    }
    let no_absolute_noise = calibrate(unweighted).unwrap();
    series.calibration_source_sha256 = no_absolute_noise.source_sha256.clone();
    assert_eq!(
        estimate(&series, &no_absolute_noise).unwrap_err(),
        Refusal::Calibration
    );
}
#[test]
fn does_not_clip_a_significantly_negative_family_into_a_valid_fit() {
    let (mut series, cal, _) = source("joint");
    for (a, e) in [(-0.001, 0.002), (0.007, -0.002)] {
        series.lorentz_deg = series
            .two_theta_deg
            .iter()
            .map(|t| {
                let angle = t.to_radians() / 2.;
                ((a + 4. * e * angle.sin()) / angle.cos()).to_degrees()
            })
            .collect();
        assert_eq!(estimate(&series, &cal).unwrap_err(), Refusal::Negative);
    }
}

use apio_xrd::broadening_profiles::{
    AssignedPeak, CalibratedScan, ProfileRefusal, estimate_from_profiles,
};

type RawReference = (
    Vec<f64>,
    Vec<f64>,
    Vec<f64>,
    Vec<AssignedPeak>,
    Vec<usize>,
    CalibrationResult,
    Value,
);

fn raw_reference() -> RawReference {
    let v: Value = serde_json::from_str(include_str!(
        "../../../tests/fixtures/broadening-raw-reference.json"
    ))
    .unwrap();
    let centers = floats(&v["centers_deg"]);
    let offsets = floats(&v["offsets_deg"]);
    let ordinates = v["profiles"].as_array().unwrap();
    let mut x = Vec::new();
    let mut y = Vec::new();
    let mut windows = Vec::new();
    for (&center, row) in centers.iter().zip(ordinates) {
        let start = x.len();
        x.extend(offsets.iter().map(|offset| center + offset));
        y.extend(floats(row));
        windows.push(AssignedPeak {
            center_deg: center,
            range_deg: [x[start], *x.last().unwrap()],
        });
    }
    let sigma = vec![v["sigma"].as_f64().unwrap(); x.len()];
    let held_out = v["holdout_indices"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_u64().unwrap() as usize)
        .collect();
    let cal = calibrate(calibration_source("known_sigma_squared_width_case")).unwrap();
    (x, y, sigma, windows, held_out, cal, v)
}
fn scan_for<'a>(
    x: &'a [f64],
    y: &'a [f64],
    noise: &'a [f64],
    windows: &'a [AssignedPeak],
    held: &'a [usize],
) -> CalibratedScan<'a> {
    CalibratedScan {
        x_deg: x,
        intensity: y,
        sigma: noise,
        peaks: windows,
        held_out: held,
        phase_id: "synthetic-phase",
        reviewed_isolated: true,
        geometry: "bragg-brentano-symmetric",
        instrument: "Hypothetical fixed instrument",
        conditions: "Synthetic fixed optics",
        wavelengths_a: &[1.5406],
        zero_bound_deg: 0.15,
    }
}
#[test]
fn raw_voigt_profiles_recover_widths_shared_calibration_and_size_strain() {
    let (x, y, noise, windows, held, cal, reference) = raw_reference();
    let before = y.clone();
    let input = scan_for(&x, &y, &noise, &windows, &held);
    let r = estimate_from_profiles(&input, &cal).unwrap();
    assert_eq!(y, before);
    let widths = floats(&reference["expected_lorentz_deg"]);
    for (p, w) in r.peaks.iter().zip(widths) {
        assert!((p.lorentz_fwhm_deg - w).abs() < 2e-7);
    }
    let expected = matrix(&reference["expected_covariance_deg2"]);
    assert!((&r.total_covariance_deg2 - &expected).norm() / expected.norm() < 2e-4);
    let common = matrix(&reference["expected_common_covariance_deg2"]);
    assert!((&r.calibration_covariance_deg2 - &common).norm() / common.norm() < 5e-4);
    assert!(r.calibration_covariance_deg2[(0, 1)].abs() > 1e-12);
    let Size::Interior { angstrom, .. } = r.estimate.size else {
        panic!("expect separated size")
    };
    let Nonnegative::Interior { value: eps, .. } = r.estimate.strain else {
        panic!("expect separated strain")
    };
    assert!((angstrom - reference["expected_size_a"].as_f64().unwrap()).abs() < 0.02);
    assert!((eps - reference["expected_strain"].as_f64().unwrap()).abs() < 5e-8);
    println!(
        "Synthetic raw: D={angstrom:.8} A, epsilon={eps:.10}, training chi-square={:.6}, max holdout z={:.6}",
        r.estimate.training_chi_square, r.estimate.max_held_z
    );
}

#[test]
fn raw_profile_rejects_multiplet_overlapping_windows_and_uncalibrated_noise() {
    let (x, y, noise, mut windows, held, cal, _) = raw_reference();
    let mut input = scan_for(&x, &y, &noise, &windows, &held);
    input.wavelengths_a = &[1.5406, 1.5444];
    assert!(matches!(
        estimate_from_profiles(&input, &cal),
        Err(ProfileRefusal::SingleLineRequired)
    ));
    input.wavelengths_a = &[1.5406];
    input.sigma = &noise[1..];
    assert!(matches!(
        estimate_from_profiles(&input, &cal),
        Err(ProfileRefusal::Observations)
    ));
    windows[0].range_deg[1] = windows[1].range_deg[0];
    let input = scan_for(&x, &y, &noise, &windows, &held);
    assert!(matches!(
        estimate_from_profiles(&input, &cal),
        Err(ProfileRefusal::Window { index: 1 })
    ));
}

#[test]
fn raw_profile_rejects_nonphysical_calibration_covariance_and_unresolved_widths() {
    let (x, y, noise, windows, held, mut cal, _) = raw_reference();
    let input = scan_for(&x, &y, &noise, &windows, &held);
    let absolute = cal.covariance.unwrap();
    let mut invalid = absolute;
    invalid[1][0] += 1.;
    cal.covariance = Some(invalid);
    assert!(matches!(
        estimate_from_profiles(&input, &cal),
        Err(ProfileRefusal::CalibrationCovariance)
    ));
    cal.covariance = Some(absolute.map(|row| row.map(|v| v * 1e8)));
    assert!(matches!(
        estimate_from_profiles(&input, &cal),
        Err(ProfileRefusal::UnresolvedWidth { .. })
    ));
}

#[test]
fn rejects_bad_training_model_even_if_held_out_widths_agree() {
    let (mut series, cal, _) = source("joint");
    for (index, shift) in [(0, 0.006), (1, -0.006), (3, -0.006), (4, 0.006)] {
        series.lorentz_deg[index] += shift;
    }
    assert_eq!(estimate(&series, &cal).unwrap_err(), Refusal::Validation);
}

use apio_xrd::rmrsln::{Branch, Curve, Measurement, replay_input::extract};
use std::collections::BTreeMap;

fn fixture() -> Branch {
    let x = vec![5., 6., 7.];
    let phases = [("0", 1.), ("1", 2.)];
    let mut branch = Branch {
        id: "0/1/7".into(),
        name: "generated fixture".into(),
        measurement: Measurement {
            x: x.clone(),
            y: vec![6.; 3],
            sigma: Some(vec![1.; 3]),
            radiation: None,
            x_unit: "deg".into(),
            y_unit: "counts".into(),
            processed: false,
        },
        settings: BTreeMap::new(),
        curves: vec![Curve {
            path: "WPPF/Profile".into(),
            x: x.clone(),
            y: vec![3.; 3],
        }],
        report: vec![],
    };
    let s = &mut branch.settings;
    for (k, v) in [
        (
            "MeasuredProfile/DataHeader/ScanInformation/AxisName[0]",
            "TwoThetaTheta",
        ),
        ("MeasuredProfile/Ka2Eliminated", "false"),
        ("WPPF/ProfileModelType[0]", "PSEUDO_VOIGT"),
        ("WPPF/DoneAutoWPPFRefinement[0]", "true"),
        (
            "PDInstrumentModel/AngleCorrection[0]/Type[0]",
            "SHIFT_AXIAL_DISPLACE",
        ),
        ("PDInstrumentModel/Optics[0]/WaveType[0]", "KAlpha"),
        ("PDInstrumentModel/Optics[0]/Target[0]", "Cu"),
        ("PDInstrumentModel/Optics[0]/WavelengthKa1[0]", "1.5406"),
        ("PDInstrumentModel/Optics[0]/WavelengthKa2[0]", "1.54439"),
        ("PDInstrumentModel/Optics[0]/Ka12Ratio[0]", "0.497"),
    ] {
        s.insert(k.into(), v.into());
    }
    for (i, v) in ["-0.0423", "0", "0"].into_iter().enumerate() {
        s.insert(
            format!(
                "PDInstrumentModel/AngleCorrection[0]/Params[0]/RPRefinableParam[{i}]/Value[0]"
            ),
            v.into(),
        );
    }
    for (i, area) in phases {
        let path = format!("PDSample/PhaseArray[0]/Phase[{i}]");
        for (k, v) in [
            ("Initialized[0]", "true"),
            ("WPFModelWPD[0]", "true"),
            ("WPDRefined[0]", "true"),
            ("ModelType[0]", "PATTERN"),
            ("SizeStrainMethod[0]", "NONE"),
            ("ProfileModel[0]/Type[0]", "PSEUDO_VOIGT"),
        ] {
            s.insert(format!("{path}/{k}"), v.into());
        }
        for row in 0..2 {
            let item = format!("{path}/DiffractionArray[0]/DiffractionDetail[{row}]");
            for (k, v) in [
                ("Location", "8"),
                ("Dvalue", "14"),
                ("FWHM", "0.1"),
                ("Asymmetry", "0.7"),
                ("EtaL", "-0.12"),
                ("EtaH", "0.65"),
                ("IntensityCal", "1000"),
                ("Height", "1000"),
            ] {
                s.insert(format!("{item}/{k}[0]/Value[0]"), v.into());
            }
            s.insert(
                format!("{item}/IntensityObs[0]/Value[0]"),
                if row == 0 {
                    area.to_string()
                } else {
                    "0".into()
                },
            );
        }
        branch.curves.push(Curve {
            path: format!("PDSample/Phase[{i}]/WPFProfile"),
            x: x.clone(),
            y: vec![area; 3],
        });
    }
    branch
}
#[test]
fn copies_exact_grid_target_and_observed_intensities_in_archive_order() {
    let b = fixture();
    let r = extract(&b).unwrap();
    assert_eq!(r.x_deg, b.measurement.x);
    assert_eq!(r.sigma, b.measurement.sigma.as_ref().unwrap());
    assert_eq!(r.target, &[3.; 3]);
    assert_eq!(
        (r.lambda1_a, r.lambda2_a, r.ka2_over_ka1, r.t0_deg),
        (1.5406, 1.54439, 0.497, -0.0423)
    );
    assert_eq!(r.phases.iter().map(|p| p.index).collect::<Vec<_>>(), [0, 1]);
    let row = &r.phases[0].rows[0];
    assert_eq!(
        (
            row.location_deg,
            row.d_a,
            row.fwhm_deg,
            row.asymmetry,
            row.eta_low,
            row.eta_high,
            row.intensity_obs
        ),
        (8., 14., 0.1, 0.7, -0.12, 0.65, 1.)
    );
    assert_eq!(r.phases[1].rows[1].intensity_obs, 0.);
}
#[test]
fn rejects_stale_curve_mixed_correctors_and_missing_records() {
    let mut b = fixture();
    b.curves[2].x[1] = 6_f64.next_up();
    assert!(extract(&b).is_err());
    let mut b = fixture();
    b.curves[2].y[1] += 1e-4;
    assert!(extract(&b).is_err());
    let mut b = fixture();
    b.measurement.sigma = None;
    assert!(extract(&b).is_err());
    let mut b = fixture();
    b.settings.insert(
        "PDInstrumentModel/AngleCorrection[0]/Params[0]/RPRefinableParam[1]/Value[0]".into(),
        "0.02".into(),
    );
    assert!(extract(&b).is_err());
    let mut b = fixture();
    b.settings.remove("PDSample/PhaseArray[0]/Phase[0]/DiffractionArray[0]/DiffractionDetail[1]/IntensityObs[0]/Value[0]");
    assert!(extract(&b).is_err());
    let mut b = fixture();
    b.settings.insert(
        "PDInstrumentModel#2/@archiveMember".into(),
        "ambiguous".into(),
    );
    assert!(extract(&b).is_err());
}

#[test]
#[ignore = "requires two authorized local RMRSln archives"]
fn real_archive_adapter_preserves_measured_grid_and_reflection_counts() {
    for (name, branch, counts, t0) in [
        (
            "APIO_REPLAY_ARCHIVE_A",
            "0/1/7",
            vec![581],
            -0.042_302_702_837_291_87,
        ),
        (
            "APIO_REPLAY_ARCHIVE_B",
            "0/1/19",
            vec![290, 580],
            -0.099_999_999_999_139_12,
        ),
    ] {
        let path = std::env::var_os(name).expect("authorized local archive");
        let bytes = std::fs::read(&path).unwrap();
        let package = apio_xrd::rmrsln::read(&bytes, Some(branch)).unwrap();
        let archive = package.selected.unwrap();
        let input = extract(&archive).unwrap();
        assert_eq!(input.x_deg.len(), 5275);
        assert!(std::ptr::eq(input.x_deg, archive.measurement.x.as_slice()));
        assert!(std::ptr::eq(
            input.sigma,
            archive.measurement.sigma.as_ref().unwrap().as_slice()
        ));
        assert_eq!(input.t0_deg, t0);
        assert_eq!(
            input
                .phases
                .iter()
                .map(|p| p.rows.len())
                .collect::<Vec<_>>(),
            counts
        );
        assert_eq!(std::fs::read(path).unwrap(), bytes);
    }
}

#[test]
#[ignore = "requires two authorized local RMRSln archives"]
fn real_archive_projection_matches_independent_same_grid_reference() {
    use apio_xrd::rmrsln::replay_preview::preview_v1;
    use sha2::{Digest, Sha256};
    for (name, branch, expected) in [
        ("APIO_REPLAY_ARCHIVE_A", "0/1/7", 1.795_652_833_517_331_6),
        ("APIO_REPLAY_ARCHIVE_B", "0/1/19", 4.029_571_030_000_75),
    ] {
        let path = std::env::var_os(name).expect("authorized local archive");
        let bytes = std::fs::read(&path).unwrap();
        let hash = format!("{:x}", Sha256::digest(&bytes));
        assert!(
            preview_v1(&bytes, branch, &"0".repeat(64))
                .unwrap_err()
                .to_string()
                .contains("RMRS_REPLAY_STALE")
        );
        let got = preview_v1(&bytes, branch, &hash).unwrap();
        assert_eq!(got.x_deg.len(), 5275);
        assert_eq!(got.x_deg.len(), got.replay.projected.len());
        assert_eq!(got.archived_peaks.len(), got.replay.projected.len());
        assert_eq!(got.branch_id, branch);
        assert_eq!(got.archive_sha256, hash);
        assert!(
            (got.replay.weighted_rel_pct - expected).abs() < 2e-10,
            "{name}: {}",
            got.replay.weighted_rel_pct
        );
        let repeat = preview_v1(&bytes, branch, &hash).unwrap();
        assert_eq!(got.replay.request_sha256, repeat.replay.request_sha256);
        assert!(
            got.replay
                .projected
                .iter()
                .zip(repeat.replay.projected.iter())
                .all(|(a, b)| a.to_bits() == b.to_bits())
        );
        assert_eq!(std::fs::read(path).unwrap(), bytes);
    }
}

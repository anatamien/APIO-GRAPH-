use apio_xrd::{FitRequest, calculate};
use serde_json::{Value, json};

fn cif(a: f64, group: &str) -> String {
    format!(
        "data_free\n_cell_length_a {a}\n_cell_length_b {a}\n_cell_length_c {a}\n_cell_angle_alpha 90\n_cell_angle_beta 90\n_cell_angle_gamma 90\n_space_group_name_H-M_alt '{group}'\nloop_\n_atom_site_label\n_atom_site_type_symbol\n_atom_site_fract_x\n_atom_site_fract_y\n_atom_site_fract_z\nC1 C 0 0 0\nC2 C 0.5 0.5 0.5\n"
    )
}
// Analytic density independent of the production profile and reflection code.
fn gaussian(x: f64, center: f64, width: f64) -> f64 {
    let sigma = width / (2. * (2. * 2_f64.ln()).sqrt());
    (-0.5 * ((x - center) / sigma).powi(2)).exp() / (sigma * (2. * std::f64::consts::PI).sqrt())
}
fn bragg(n: f64, a: f64) -> f64 {
    2. * (1.5406 * n.sqrt() / (2. * a)).asin().to_degrees()
}
fn request(method: &str) -> Value {
    let x: Vec<_> = (0..2001).map(|i| 10. + i as f64 * 0.02).collect();
    let y: Vec<_> = x
        .iter()
        .map(|&x| {
            10. + 120. * gaussian(x, bragg(1., 5.), 0.18) + 75. * gaussian(x, bragg(2., 5.), 0.18)
        })
        .collect();
    json!({"x":x,"y":y,"weights":vec![1.;2001],"phases":[{"id":"free","name":"Free intensities","text":cif(5.,"P m -3 m")}],
        "settings":{"min_angle":10.,"max_angle":50.,"wavelength":1.5406,"wavelength2":null,"ratio":0.,
        "background_step":3.,"background_flex":1.,"cell_range":0.02,"zero_range":0.15,
        "layered":false,"instrument":null,"wpd":false,"profile_model":"voigt",
        "anchors":{"anchors":([10.,20.,40.,50.].map(|x|json!({"two_theta_deg":x,"level":10.,"tolerance":0.1}))),"reviewed":true,"source":"independent fixture","independent_of_profile":true},
        "decomposition":{"method":method,"gaussian_fwhm_deg":0.18,"lorentzian_fwhm_deg":0.,"refine_cell":false,"refine_zero":false,"refine_width":false}}})
}
fn run(value: Value) -> Value {
    let input: FitRequest = serde_json::from_value(value).unwrap();
    serde_json::to_value(calculate(input, |_| {}).unwrap()).unwrap()
}

// Cubic a=2 Å. Only {100} contributes within 80..110° for the lines
// below; the next possible family starts above 163°. Use independent
// analytic densities rather than the production spectrum/profile code.
fn discrete_request(method: &str, lines: &[(f64, f64)], expected: &[(f64, f64)]) -> Value {
    let mut r = request(method);
    let x: Vec<_> = (0..=1500).map(|i| 80. + i as f64 * 0.02).collect();
    let y: Vec<_> = x
        .iter()
        .map(|&x| {
            10. + expected
                .iter()
                .map(|&(w, area)| area * gaussian(x, 2. * (w / 4.).asin().to_degrees(), 0.18))
                .sum::<f64>()
        })
        .collect();
    r["weights"] = json!(vec![1.; x.len()]);
    r["x"] = json!(x);
    r["y"] = json!(y);
    r["phases"][0]["text"] = json!(cif(2., "P m -3 m"));
    let s = &mut r["settings"];
    s["min_angle"] = json!(80.);
    s["max_angle"] = json!(110.);
    s["wavelength"] = json!(lines[0].0);
    s["radiation_lines"] = json!(
        lines
            .iter()
            .map(|&(w, a)| json!({
                "wavelength_a":w, "relative_intensity":a
            }))
            .collect::<Vec<_>>()
    );
    s["anchors"]["anchors"] = json!(
        [80., 90., 100., 110.].map(|x| json!({"two_theta_deg":x,"level":10.,"tolerance":0.1}))
    );
    r
}

#[test]
fn discrete_five_lines_keep_order_weights_and_integrated_area() {
    // The total intensity would overflow if summed before rescaling.
    let lines = [
        (3.2, 2e307),
        (3.1, 4e307),
        (3., 6e307),
        (2.9, 8e307),
        (2.8, 1e308),
    ];
    let expected = [(3.2, 10.), (3.1, 20.), (3., 30.), (2.9, 40.), (2.8, 50.)];
    for method in ["pawley", "le-bail"] {
        let out = run(discrete_request(method, &lines, &expected));
        let report = &out["decomposition"];
        assert_eq!(report["groups"].as_array().unwrap().len(), 1);
        let group = &report["groups"][0];
        assert!((group["integrated_intensity"].as_f64().unwrap() - 150.).abs() < 1e-6);
        assert!(
            (group["two_theta_deg"].as_f64().unwrap() - 2. * 0.8_f64.asin().to_degrees()).abs()
                < 1e-9
        );
        assert!(
            out["rwp_pct"].as_f64().unwrap() < 1e-6,
            "{method}: {report}"
        );
        assert!(report["notes"].as_array().unwrap().iter().any(|note| {
            let note = note.as_str().unwrap();
            note.contains("discrete") && note.contains("FWHM") && note.contains("Rigaku")
        }));
    }
}

#[test]
fn discrete_only_last_line_is_accessible_and_defines_envelope() {
    // The unavailable lines must neither restrict enumeration nor leave
    // less than one unit of area in the only accessible line.
    let lines = [(4.5, 1e200), (4.4, 1.), (4.3, 1.), (4.2, 1.), (2.8, 1e-100)];
    for method in ["pawley", "le-bail"] {
        let out = run(discrete_request(method, &lines, &[(2.8, 80.)]));
        let group = &out["decomposition"]["groups"][0];
        assert!((group["integrated_intensity"].as_f64().unwrap() - 80.).abs() < 1e-6);
        assert!(
            (group["two_theta_deg"].as_f64().unwrap() - 2. * 0.7_f64.asin().to_degrees()).abs()
                < 1e-9
        );
        assert!(out["rwp_pct"].as_f64().unwrap() < 1e-6);
    }
}

#[test]
fn discrete_validation_guards_lists_modes_and_legacy_alias() {
    let lines = [(3.2, 1.), (3.1, 2.), (3., 3.), (2.9, 4.), (2.8, 5.)];
    for n in 1..=5 {
        let r = discrete_request("pawley", &lines[..n], &[]);
        let input: FitRequest = serde_json::from_value(r).unwrap();
        apio_xrd::validate(&input).unwrap();
    }
    let base = discrete_request("pawley", &lines, &[]);
    let mut too_many = base["settings"]["radiation_lines"].clone();
    too_many
        .as_array_mut()
        .unwrap()
        .push(json!({"wavelength_a":2.7,"relative_intensity":1.}));
    for (field, bad) in [
        ("radiation_lines", json!([])),
        ("radiation_lines", too_many),
        ("wavelength", json!(3.1)),
        ("wavelength2", json!(3.1)),
        ("ratio", json!(0.1)),
    ] {
        let mut r = base.clone();
        r["settings"][field] = bad;
        let input: FitRequest = serde_json::from_value(r).unwrap();
        assert!(apio_xrd::validate(&input).is_err(), "{field}");
    }
    for (field, bad) in [
        ("wavelength_a", 3.2),
        ("wavelength_a", 0.09),
        ("wavelength_a", 5.1),
        ("relative_intensity", 0.),
        ("relative_intensity", -1.),
        ("relative_intensity", f64::from_bits(1)),
        ("relative_intensity", f64::from_bits(5)),
    ] {
        let mut r = base.clone();
        r["settings"]["radiation_lines"][4][field] = json!(bad);
        let input: FitRequest = serde_json::from_value(r).unwrap();
        assert!(apio_xrd::validate(&input).is_err(), "{field}={bad}");
    }
    for wpd in [false, true] {
        let mut r = base.clone();
        let s = &mut r["settings"];
        s["decomposition"] = Value::Null;
        s["profile_model"] = Value::Null;
        s["wpd"] = json!(wpd);
        let input: FitRequest = serde_json::from_value(r).unwrap();
        assert!(apio_xrd::validate(&input).is_err(), "wpd={wpd}");
    }
    for (field, bad) in [
        ("relative_intensity", json!("NaN")),
        ("wavelength_a", json!("inf")),
        ("fwhm", json!(0.001)),
    ] {
        let mut r = base.clone();
        r["settings"]["radiation_lines"][0][field] = bad;
        assert!(serde_json::from_value::<FitRequest>(r).is_err(), "{field}");
    }
}

#[test]
fn discrete_exact_wire_preserves_both_line_fields_and_primary() {
    let mut r = discrete_request("pawley", &[(3.2, 1.)], &[]);
    r["settings"]["wavelength"] = json!("1.5406000000000002");
    r["settings"]["radiation_lines"] = json!([{
        "wavelength_a":"1.5406000000000002","relative_intensity":"0.10000000000000002"
    }]);
    let mut wire = serde_json::to_string(&r).unwrap();
    for _ in 0..2 {
        let decoded: FitRequest = serde_json::from_str(&wire).unwrap();
        apio_xrd::validate(&decoded).unwrap();
        wire = serde_json::to_string(&decoded).unwrap();
        let encoded: Value = serde_json::from_str(&wire).unwrap();
        assert_eq!(
            encoded["settings"]["wavelength"],
            r["settings"]["wavelength"]
        );
        assert_eq!(
            encoded["settings"]["radiation_lines"],
            r["settings"]["radiation_lines"]
        );
    }
    let legacy: FitRequest = serde_json::from_value(request("pawley")).unwrap();
    let encoded = serde_json::to_value(&legacy).unwrap();
    assert!(encoded["settings"]["wavelength"].is_number());
    assert!(encoded["settings"].get("radiation_lines").is_none());
}

#[test]
fn independent_gaussian_areas_and_method_identity_without_atomic_extinction() {
    for (method, engine) in [("pawley", "apio-xrd-7"), ("le-bail", "apio-xrd-8")] {
        let out = run(request(method));
        assert_eq!(out["engine_version"], engine);
        assert_eq!(out["phases"], json!([]));
        assert_eq!(out["composition_sensitive"], false);
        assert!(out["wpd"].is_null() && out["refinement"].is_null());
        let report = &out["decomposition"];
        assert_eq!(report["method"], method);
        assert_eq!(report["stop"], "converged");
        for (n, area) in [(1., 120.), (2., 75.)] {
            let group = report["groups"]
                .as_array()
                .unwrap()
                .iter()
                .find(|g| (g["two_theta_deg"].as_f64().unwrap() - bragg(n, 5.)).abs() < 1e-8)
                .unwrap();
            assert!(
                (group["integrated_intensity"].as_f64().unwrap() - area).abs() < 0.02,
                "{method}: {group}"
            );
            assert!(group["sigma"].is_null());
        }
        assert!(
            out["rwp_pct"].as_f64().unwrap() < 0.01,
            "report={} rwp={}",
            out["decomposition"],
            out["rwp_pct"]
        );
        let mut changed = request(method);
        changed["phases"][0]["text"] = json!(
            cif(5., "P m -3 m").replace("C1 C 0 0 0\nC2 C 0.5 0.5 0.5", "Si1 Si 0.123 0.234 0.345")
        );
        let changed = run(changed);
        assert_eq!(changed["decomposition"]["groups"], report["groups"]);
    }
}
#[test]
fn decomposition_rejects_mixed_modes_and_unreviewed_background() {
    for (field, value) in [
        ("wpd", json!(true)),
        ("layered", json!(true)),
        ("profile_model", json!("fcj-voigt")),
    ] {
        let mut r = request("pawley");
        r["settings"][field] = value;
        let input: FitRequest = serde_json::from_value(r).unwrap();
        assert!(calculate(input, |_| {}).is_err());
    }
    let mut r = request("pawley");
    r["settings"]["anchors"]["reviewed"] = json!(false);
    let input: FitRequest = serde_json::from_value(r).unwrap();
    assert!(calculate(input, |_| {}).is_err());
}

#[test]
fn bounded_cell_zero_and_width_recover_independent_multipeak_geometry() {
    for method in ["pawley", "le-bail"] {
        let mut r = request(method);
        let x: Vec<f64> = serde_json::from_value(r["x"].clone()).unwrap();
        let actual_cell = 5.025;
        let zero = 0.045;
        let width = 0.225;
        r["y"] = json!(
            x.iter()
                .map(|&x| 10.
                    + 120. * gaussian(x, bragg(1., actual_cell) + zero, width)
                    + 75. * gaussian(x, bragg(2., actual_cell) + zero, width)
                    + 60. * gaussian(x, bragg(3., actual_cell) + zero, width)
                    + 85. * gaussian(x, bragg(4., actual_cell) + zero, width))
                .collect::<Vec<_>>()
        );
        for field in ["refine_cell", "refine_zero", "refine_width"] {
            r["settings"]["decomposition"][field] = json!(true);
        }
        let out = run(r);
        assert_eq!(
            out["decomposition"]["stop"], "converged",
            "report={} rwp={}",
            out["decomposition"], out["rwp_pct"]
        );
        assert!(
            (out["decomposition"]["phases"][0]["cell"]["a"]
                .as_f64()
                .unwrap()
                - actual_cell)
                .abs()
                < 2e-5,
            "report={} rwp={}",
            out["decomposition"],
            out["rwp_pct"]
        );
        assert!(
            (out["zero_shift_deg"].as_f64().unwrap() - zero).abs() < 0.0002,
            "report={} rwp={}",
            out["decomposition"],
            out["rwp_pct"]
        );
        assert!(
            (out["decomposition"]["gaussian_fwhm_deg"].as_f64().unwrap() - width).abs() < 0.0002,
            "report={} rwp={}",
            out["decomposition"],
            out["rwp_pct"]
        );
        assert!(
            out["decomposition"]["lorentzian_fwhm_deg"]
                .as_f64()
                .unwrap()
                < 0.0002,
            "report={} rwp={}",
            out["decomposition"],
            out["rwp_pct"]
        );
        assert!(
            out["rwp_pct"].as_f64().unwrap() < 0.01,
            "report={} rwp={}",
            out["decomposition"],
            out["rwp_pct"]
        );
    }
}

#[test]
fn doublet_instrument_and_mask_preserve_areas_and_original_observations() {
    for method in ["pawley", "le-bail"] {
        let mut r = request(method);
        r["settings"]["wavelength2"] = json!(1.5444);
        r["settings"]["ratio"] = json!(0.5);
        r["settings"]["instrument"] = json!([0., 0., 0.0064]);
        r["settings"]["excluded_ranges"] = json!([[24., 24.5]]);
        let x: Vec<f64> = serde_json::from_value(r["x"].clone()).unwrap();
        let y: Vec<_> = x
            .iter()
            .map(|&x| {
                if (24. ..=24.5).contains(&x) {
                    1e7
                } else {
                    [1_f64, 2., 3.]
                        .iter()
                        .map(|&n| {
                            let center = bragg(n, 5.);
                            let second = 2. * (1.5444 * n.sqrt() / 10.).asin().to_degrees();
                            90. * (2. * gaussian(x, center, (0.18_f64.powi(2) + 0.0064).sqrt())
                                + gaussian(x, second, (0.18_f64.powi(2) + 0.0064).sqrt()))
                                / 3.
                        })
                        .sum::<f64>()
                        + 10.
                }
            })
            .collect();
        r["y"] = json!(y);
        let out = run(r);
        for (i, &x) in x.iter().enumerate() {
            assert_eq!(out["observed"][i].as_f64().unwrap(), y[i]);
            if (24. ..=24.5).contains(&x) {
                assert_eq!(out["weights"][i], 0.);
            }
        }
        for n in [1., 2., 3.] {
            let group = out["decomposition"]["groups"]
                .as_array()
                .unwrap()
                .iter()
                .find(|g| (g["two_theta_deg"].as_f64().unwrap() - bragg(n, 5.)).abs() < 1e-8)
                .unwrap();
            assert!(
                (group["integrated_intensity"].as_f64().unwrap() - 90.).abs() < 0.02,
                "{method}: {group}"
            );
        }
        assert!(
            out["rwp_pct"].as_f64().unwrap() < 0.02,
            "report={} rwp={}",
            out["decomposition"],
            out["rwp_pct"]
        );
    }
}

#[test]
fn identical_cross_phase_patterns_keep_identity_and_expose_rank_ambiguity() {
    for method in ["pawley", "le-bail"] {
        let mut r = request(method);
        let mut second = r["phases"][0].clone();
        second["id"] = json!("other");
        r["phases"].as_array_mut().unwrap().push(second);
        let out = run(r);
        let report = &out["decomposition"];
        assert_eq!(out["contributions"][1]["phase_id"], "other");
        assert!(
            report["intensity_rank"].as_u64().unwrap()
                < report["groups"].as_array().unwrap().len() as u64
        );
        assert!(report["intensity_condition"].is_null());
        assert!(
            report["correlations"]
                .as_array()
                .unwrap()
                .iter()
                .any(|c| c["value"].as_f64().unwrap() > 0.999999)
        );
        if method == "le-bail" {
            assert_eq!(
                out["contributions"][0]["values"],
                out["contributions"][1]["values"]
            );
        }
    }
}

#[test]
fn vesta_half_translation_is_repaired_only_in_symmetry_operations() {
    let clean = cif(2., "P 1").replace("_space_group_name_H-M_alt 'P 1'\n", "")
        + "loop_\n_space_group_symop_operation_xyz\n'x, y, z'\n'-x, y, -z+1/2'\n";
    let vesta = clean.replace("-z+1/2'", "-z+1/2t'");
    let mut r = discrete_request(
        "pawley",
        &[(3.2, 1.), (3.1, 2.), (3., 3.), (2.9, 4.), (2.8, 5.)],
        &[(2.8, 80.)],
    );
    r["phases"][0]["text"] = json!(clean);
    let reference = run(r.clone());
    r["phases"][0]["text"] = json!(vesta);
    let repaired = run(r.clone());
    assert_eq!(
        repaired["decomposition"]["groups"],
        reference["decomposition"]["groups"]
    );
    assert_eq!(repaired["calculated"], reference["calculated"]);
    let warning = |out: &Value| {
        out["decomposition"]["phases"][0]["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .any(|d| d.as_str().unwrap().contains("Normalized VESTA 1/2t"))
    };
    assert!(warning(&repaired));
    assert!(!warning(&reference));
    for bad in [
        vesta.replace("1/2t", "1/2tt"),
        vesta.replace(
            "data_free\n",
            "data_free\n_space_group_name_H-M_alt 'P m -3 m'\n",
        ),
    ] {
        r["phases"][0]["text"] = json!(bad);
        let input: FitRequest = serde_json::from_value(r.clone()).unwrap();
        assert!(calculate(input, |_| {}).is_err(), "{bad}");
    }
}

#[test]
fn explicit_incomplete_space_group_and_missing_symmetry_are_rejected() {
    for text in [
        cif(5., "P m -3 m") + "loop_\n_space_group_symop_operation_xyz\n'x,y,z'\n",
        cif(5., "P m -3 m").replace("_space_group_name_H-M_alt 'P m -3 m'\n", ""),
    ] {
        let mut r = request("pawley");
        r["phases"][0]["text"] = json!(text);
        let input: FitRequest = serde_json::from_value(r).unwrap();
        assert!(calculate(input, |_| {}).is_err());
    }
}

#[test]
fn decomposition_widths_keep_exact_decimal_transport_between_native_hops() {
    let input: FitRequest = serde_json::from_value(request("pawley")).unwrap();
    let encoded = serde_json::to_value(&input).unwrap();
    assert!(encoded["settings"]["decomposition"]["gaussian_fwhm_deg"].is_string());
    assert!(encoded["settings"]["decomposition"]["lorentzian_fwhm_deg"].is_string());
    let mut encoded = encoded;
    encoded["settings"]["decomposition"]["gaussian_fwhm_deg"] = json!("0.10000000000000002");
    let decoded: FitRequest = serde_json::from_value(encoded).unwrap();
    let encoded = serde_json::to_string(&decoded).unwrap();
    let decoded: FitRequest = serde_json::from_str(&encoded).unwrap();
    assert_eq!(
        decoded.settings.decomposition.unwrap().gaussian_fwhm_deg,
        0.10000000000000002
    );
}

#[test]
fn partial_doublet_preserves_area_of_the_accessible_component() {
    let lambda_secondary = 1.54;
    let center = 2. * (lambda_secondary * 5_f64.sqrt() / 4.).asin().to_degrees();
    let x: Vec<_> = (0..351).map(|i| 114. + f64::from(i) * 0.02).collect();
    let y: Vec<_> = x
        .iter()
        .map(|&v| 10. + 80. * gaussian(v, center, 0.18))
        .collect();
    for method in ["pawley", "le-bail"] {
        let mut r = request(method);
        r["x"] = json!(x);
        r["y"] = json!(y);
        r["weights"] = json!(vec![1.; x.len()]);
        r["phases"][0]["text"] = json!(cif(2., "P m -3 m"));
        r["settings"]["min_angle"] = json!(114.);
        r["settings"]["max_angle"] = json!(121.);
        r["settings"]["wavelength"] = json!(2.);
        r["settings"]["wavelength2"] = json!(lambda_secondary);
        r["settings"]["ratio"] = json!(0.5);
        r["settings"]["anchors"]["anchors"] = json!(
            [114., 116., 119., 121.]
                .map(|x| json!({"two_theta_deg":x,"level":10.,"tolerance":0.1}))
        );
        let out = run(r);
        let group = out["decomposition"]["groups"]
            .as_array()
            .unwrap()
            .iter()
            .find(|g| (g["two_theta_deg"].as_f64().unwrap() - center).abs() < 1e-8)
            .unwrap();
        let area = group["integrated_intensity"].as_f64().unwrap();
        assert!(
            (area - 80.).abs() < 0.02,
            "{method}: expected 80, got {area}"
        );
    }
}

#[test]
fn fixed_large_mode_matches_dense_profile_and_reports_only_computed_diagnostics() {
    let mut legacy = request("pawley");
    legacy["settings"]["excluded_ranges"] = json!([[21., 21.1]]);
    let dense = run(legacy.clone());
    legacy["settings"]["decomposition"]["solver"] = json!("large-fixed-v1");
    let large = run(legacy);
    assert_eq!(dense["engine_version"], "apio-xrd-7");
    assert_eq!(large["engine_version"], "apio-xrd-9");
    assert_eq!(large["decomposition"]["stop"], "converged");
    assert_eq!(large["decomposition"]["evaluations"], 1);
    for field in ["intensity_rank", "intensity_condition", "correlations"] {
        assert_eq!(large["decomposition"].get(field), Some(&Value::Null));
    }
    assert!(dense["decomposition"]["intensity_rank"].is_u64());
    assert!(dense["decomposition"]["correlations"].is_array());
    assert_eq!(dense["weights"], large["weights"]);
    assert_eq!(dense["exclusions"], large["exclusions"]);
    assert_eq!(dense["background"], large["background"]);
    for (a, b) in dense["calculated"]
        .as_array()
        .unwrap()
        .iter()
        .zip(large["calculated"].as_array().unwrap())
    {
        assert!((a.as_f64().unwrap() - b.as_f64().unwrap()).abs() < 1e-6);
    }
}

#[test]
fn fixed_large_mode_refuses_sharing_and_geometry_refinement() {
    for (method, flag) in [
        ("le-bail", None),
        ("pawley", Some("refine_cell")),
        ("pawley", Some("refine_zero")),
        ("pawley", Some("refine_width")),
    ] {
        let mut r = request(method);
        let recipe = &mut r["settings"]["decomposition"];
        recipe["solver"] = json!("large-fixed-v1");
        if let Some(flag) = flag {
            recipe[flag] = json!(true);
        }
        let input: FitRequest = serde_json::from_value(r).unwrap();
        let err = calculate(input, |_| {})
            .err()
            .expect("invalid solver combination");
        assert!(format!("{err:#}").contains("XRD_DECOMPOSITION_LONG_MODE"));
    }
}

#[test]
fn fixed_large_mode_solves_complete_group_set_above_dense_limit() {
    let mut r = request("pawley");
    let a = 12.4;
    let x: Vec<_> = (0..401).map(|i| 10. + i as f64 / 10.).collect();
    let y: Vec<_> = x
        .iter()
        .map(|&x| 10. + 120. * gaussian(x, bragg(4., a), 0.18))
        .collect();
    r["x"] = json!(x);
    r["y"] = json!(y);
    r["weights"] = json!(vec![1.; x.len()]);
    let structure = cif(a, "P 1")
        .replace("_cell_length_b 12.4", "_cell_length_b 13.1")
        .replace("_cell_length_c 12.4", "_cell_length_c 14.2");
    r["phases"][0]["text"] = json!(structure);
    let dense = calculate(serde_json::from_value(r.clone()).unwrap(), |_| {});
    assert!(
        format!(
            "{:#}",
            dense
                .err()
                .expect("fixture must exceed dense resource budget")
        )
        .contains("XRD_DECOMPOSITION_GROUP_LIMIT")
    );
    r["settings"]["decomposition"]["solver"] = json!("large-fixed-v1");
    let long = run(r);
    let report = &long["decomposition"];
    assert_eq!(report["stop"], "converged");
    let groups = report["groups"].as_array().unwrap();
    assert!(
        groups.len() > 256 && groups.len() <= 1024,
        "{}",
        groups.len()
    );
    assert!(groups.iter().any(|g| {
        g["hkls"]
            .as_array()
            .unwrap()
            .iter()
            .any(|h| h == &json!([-2, 0, 0]))
    }));
    assert!(long["rwp_pct"].as_f64().unwrap() < 1e-6);
}

#[test]
fn large_fixed_le_bail_matches_legacy_and_reports_absent_diagnostics() {
    let mut r = request("le-bail");
    r["settings"]["excluded_ranges"] = json!([[21., 21.1]]);
    let dense = run(r.clone());
    r["settings"]["decomposition"]["solver"] = json!("large-fixed-le-bail-v1");
    let large = run(r);
    assert_eq!(dense["engine_version"], "apio-xrd-8");
    assert_eq!(large["engine_version"], "apio-xrd-10");
    let gap_notes = |result: &Value| {
        result["decomposition"]["notes"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|note| {
                note.as_str()
                    .unwrap()
                    .contains("Fixed sharing objective gap")
            })
            .count()
    };
    assert_eq!(gap_notes(&dense), 0);
    assert_eq!(gap_notes(&large), 1);
    for key in [
        "calculated",
        "observed",
        "background",
        "weights",
        "residual",
        "rwp_pct",
        "exclusions",
    ] {
        assert_eq!(large[key], dense[key], "{key}");
    }
    let report = &large["decomposition"];
    assert_eq!(report["method"], "le-bail");
    assert_eq!(report["groups"], dense["decomposition"]["groups"]);
    assert_eq!(report["stop"], dense["decomposition"]["stop"]);
    assert_eq!(report["iterations"], dense["decomposition"]["iterations"]);
    assert_eq!(report["evaluations"], 1);
    for field in ["intensity_rank", "intensity_condition", "correlations"] {
        assert_eq!(report.get(field), Some(&Value::Null));
    }
}

#[test]
fn large_fixed_le_bail_refuses_an_objective_bound_outside_the_final_positive_support() {
    // At 10 degrees the nearest allowed reflection is over 7 degrees away:
    // this narrow Gaussian model has no represented density at the first row.
    let mut r = request("le-bail");
    r["y"][0] = json!(101.);
    let dense = run(r.clone());
    r["settings"]["decomposition"]["solver"] = json!("large-fixed-le-bail-v1");
    let large = run(r);
    let note = large["decomposition"]["notes"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .find(|s| s.starts_with("Fixed sharing objective gap:"))
        .unwrap();
    assert!(note.contains("unavailable: included positive target"));
    assert!(!note.contains("upper="));
    for field in ["stop", "iterations", "groups"] {
        assert_eq!(large["decomposition"][field], dense["decomposition"][field]);
    }
    assert_eq!(large["rwp_pct"], dense["rwp_pct"]);
}

#[test]
fn large_fixed_le_bail_rejects_mismatched_methods_and_refined_geometry() {
    for (method, flag) in [
        ("pawley", None),
        ("le-bail", Some("refine_cell")),
        ("le-bail", Some("refine_zero")),
        ("le-bail", Some("refine_width")),
    ] {
        let mut r = request(method);
        let recipe = &mut r["settings"]["decomposition"];
        recipe["solver"] = json!("large-fixed-le-bail-v1");
        if let Some(flag) = flag {
            recipe[flag] = json!(true);
        }
        let input: FitRequest = serde_json::from_value(r).unwrap();
        let err = calculate(input, |_| {})
            .err()
            .expect("invalid solver combination");
        assert!(format!("{err:#}").contains("XRD_DECOMPOSITION_LONG_SHARING_MODE"));
    }
}

#[test]
fn large_fixed_le_bail_retains_the_complete_group_set_above_dense_limit() {
    let mut r = request("le-bail");
    let a = 12.4;
    let x: Vec<_> = (0..401).map(|i| 10. + i as f64 / 10.).collect();
    r["x"] = json!(x);
    r["y"] = json!(vec![10.; 401]);
    r["weights"] = json!(vec![1.; 401]);
    r["phases"][0]["text"] = json!(
        cif(a, "P 1")
            .replace("_cell_length_b 12.4", "_cell_length_b 13.1")
            .replace("_cell_length_c 12.4", "_cell_length_c 14.2")
    );
    let dense = calculate(serde_json::from_value(r.clone()).unwrap(), |_| {});
    assert!(
        format!("{:#}", dense.err().expect("legacy mode must refuse"))
            .contains("XRD_DECOMPOSITION_GROUP_LIMIT")
    );
    r["settings"]["decomposition"]["solver"] = json!("large-fixed-le-bail-v1");
    let result = run(r);
    let groups = result["decomposition"]["groups"].as_array().unwrap();
    assert!(groups.len() > 256 && groups.len() <= 1024);
    assert_eq!(result["decomposition"]["stop"], "converged");
    assert!(
        groups
            .iter()
            .all(|g| g["integrated_intensity"].as_f64().unwrap() < 1e-8)
    );
}

#[test]
fn large_le_bail_distinguishes_stable_curve_from_exact_cross_phase_ambiguity() {
    let mut r = request("le-bail");
    let single = r.clone();
    let duplicate = r["phases"][0].clone();
    r["phases"].as_array_mut().unwrap().push(duplicate);
    r["phases"][1]["id"] = json!("duplicate");
    let dense = run(r.clone());
    r["settings"]["decomposition"]["solver"] = json!("large-fixed-le-bail-v1");
    let large = run(r);
    let d = &large["decomposition"];
    assert_eq!(d["stop"], "converged");
    assert_eq!(large["calculated"], dense["calculated"]);
    assert_eq!(large["rwp_pct"], dense["rwp_pct"]);
    let groups = d["groups"].as_array().unwrap();
    let df = dense["decomposition"]["groups"].as_array().unwrap();
    assert_eq!(groups.len(), df.len());
    for (a, b) in groups.iter().zip(df) {
        assert_eq!(a["id"], b["id"]);
        assert_eq!(a["integrated_intensity"], b["integrated_intensity"]);
        if a["two_theta_deg"].as_f64().unwrap() < 45.0 {
            assert_eq!(a["inseparable"], true);
        }
    }
    let contains = |start: &str| {
        d["notes"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v.as_str().unwrap().starts_with(start))
    };
    assert!(contains(
        "Fixed sharing terminal diagnostics: profile step small; area iteration tolerance met"
    ));
    assert!(contains("Fixed sharing exact overlaps:"));
    let mut single = single;
    single["settings"]["decomposition"]["solver"] = json!("large-fixed-le-bail-v1");
    let control = run(single);
    assert!(control["rwp_pct"].as_f64().unwrap() < 1e-4);
    let active = control["decomposition"]["groups"].as_array().unwrap();
    let area = |angle: f64| {
        active
            .iter()
            .find(|g| (g["two_theta_deg"].as_f64().unwrap() - angle).abs() < 1e-8)
            .unwrap()["integrated_intensity"]
            .as_f64()
            .unwrap()
    };
    assert!((area(bragg(1., 5.)) - 120.).abs() < 1e-6);
    assert!((area(bragg(2., 5.)) - 75.).abs() < 1e-6);
    assert!(
        control["decomposition"]["notes"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v
                .as_str()
                .unwrap()
                .starts_with("Fixed sharing exact overlaps: 0 supported groups"))
    );
}

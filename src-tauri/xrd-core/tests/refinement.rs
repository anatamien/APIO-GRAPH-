use apio_xrd::parameters::{ParameterLink, ParameterOverride};
use apio_xrd::refinement::RefinementRecipe;
use apio_xrd::{CifInput, FitRequest, ParameterRequest, Settings, calculate, parameter_specs};

fn settings() -> Settings {
    Settings {
        decomposition: None,
        min_angle: 10.,
        max_angle: 70.,
        wavelength: 1.5406,
        radiation_lines: None,
        wavelength2: None,
        ratio: 0.,
        background_step: 3.,
        background_flex: 1.,
        cell_range: 0.04,
        zero_range: 0.15,
        layered: false,
        profile_model: None,
        fcj_geometry: None,
        instrument: None,
        wpd: false,
        anchors: None,
        excluded_ranges: Vec::new(),
    }
}

#[test]
fn fcj_requires_explicit_fixed_geometry_and_preserves_old_modes() {
    let mut r = request();
    r.refinement = Some(RefinementRecipe::default());
    r.settings.profile_model = Some(apio_xrd::profile::ProfileModel::FcjVoigt);
    r.settings.instrument = Some([0., 0., 0.04]);
    assert!(
        apio_xrd::validate(&r)
            .unwrap_err()
            .to_string()
            .contains("XRD_FCJ_GEOMETRY")
    );
    let g = apio_xrd::fcj::Geometry {
        model: apio_xrd::fcj::GeometryModel::ParallelRectangular,
        radius_mm: 200.,
        sample_height_mm: 4.,
        detector_height_mm: 2.,
    };
    r.settings.fcj_geometry = Some(g);
    let result = calculate(r, |_| {}).unwrap();
    assert_eq!(result.engine_version, "apio-xrd-6");
    assert_eq!(
        result.refinement.unwrap().warm_start,
        "fcj-voigt-pattern-search-v1"
    );
    assert!(result.phases[0].size_a.unwrap() > 0.);
    let mut old = request();
    old.settings.fcj_geometry = Some(g);
    assert!(apio_xrd::validate(&old).is_err());
    let mut invalid = request();
    invalid.settings.profile_model = Some(apio_xrd::profile::ProfileModel::FcjVoigt);
    invalid.settings.instrument = Some([0., 0., 0.04]);
    invalid.settings.fcj_geometry = Some(g);
    invalid.refinement = Some(RefinementRecipe::default());
    // Conservative bound covers the entire allowed cell search, not just the
    // nominal model. Enlarge this synthetic cell without changing wavelength.
    for axis in ['a', 'b', 'c'] {
        invalid.phases[0].text = invalid.phases[0].text.replace(
            &format!("_cell_length_{axis} 5"),
            &format!("_cell_length_{axis} 20"),
        );
    }
    invalid.settings.fcj_geometry = Some(apio_xrd::fcj::Geometry {
        sample_height_mm: 10.,
        detector_height_mm: 10.,
        ..g
    });
    assert!(
        apio_xrd::parameter_specs(ParameterRequest {
            phases: invalid.phases,
            settings: invalid.settings
        })
        .unwrap_err()
        .to_string()
        .contains("XRD_FCJ_DOMAIN")
    );
}

#[test]
fn fcj_recovers_width_and_zero_from_independent_angular_powder_fixture() {
    let data: serde_json::Value = serde_json::from_str(include_str!(
        "../../../tests/fixtures/fcj-diffraction-reference.json"
    ))
    .unwrap();
    let mut r = request();
    r.x = serde_json::from_value(data["x"].clone()).unwrap();
    r.y = serde_json::from_value(data["y"].clone()).unwrap();
    r.settings.profile_model = Some(apio_xrd::profile::ProfileModel::FcjVoigt);
    r.settings.fcj_geometry = Some(serde_json::from_value(data["geometry"].clone()).unwrap());
    r.settings.instrument = Some([0., 0., 0.04]);
    r.refinement = Some(RefinementRecipe {
        overrides: vec![ParameterOverride {
            id: "phase/reference/cell/a=b=c".into(),
            value: Some(5.),
            refine: Some(false),
            lower: None,
            upper: None,
        }],
        ..RefinementRecipe::default()
    });
    let result = calculate(r, |_| {}).unwrap();
    let report = result.refinement.unwrap();
    let value = |id: &str| {
        report
            .parameters
            .iter()
            .find(|p| p.spec.id == id)
            .unwrap()
            .spec
            .value
    };
    assert!(
        (value("phase/reference/width") - 0.35).abs() < 2e-5,
        "{}",
        value("phase/reference/width")
    );
    assert!(
        (value("global/zero") - 0.07).abs() < 2e-5,
        "{}",
        value("global/zero")
    );
    assert!(result.rwp_pct < 0.001, "{}", result.rwp_pct);
    assert!(
        report
            .parameters
            .iter()
            .all(|p| !p.spec.id.contains("asymmetry") && !p.spec.id.contains("fcj"))
    );
}

#[test]
fn split_voigt_recovers_ratio_width_and_zero_without_claiming_physical_size() {
    let data: serde_json::Value = serde_json::from_str(include_str!(
        "../../../tests/fixtures/split-voigt-diffraction-reference.json"
    ))
    .unwrap();
    for profile in data["profiles"].as_array().unwrap() {
        let mut r = request();
        r.x = serde_json::from_value(data["x"].clone()).unwrap();
        r.y = serde_json::from_value(profile["y"].clone()).unwrap();
        r.settings.profile_model = Some(apio_xrd::profile::ProfileModel::SplitVoigt);
        r.settings.instrument = Some([0., 0., 0.04]);
        r.refinement = Some(RefinementRecipe {
            overrides: vec![ParameterOverride {
                id: "phase/reference/cell/a=b=c".into(),
                value: Some(5.),
                refine: Some(false),
                lower: None,
                upper: None,
            }],
            ..RefinementRecipe::default()
        });
        let result = calculate(r, |_| {}).unwrap();
        assert_eq!(result.engine_version, "apio-xrd-5");
        let report = result.refinement.unwrap();
        assert_eq!(report.warm_start, "split-voigt-pattern-search-v1");
        let value = |id: &str| {
            report
                .parameters
                .iter()
                .find(|p| p.spec.id == id)
                .unwrap()
                .spec
                .value
        };
        assert!(
            (value("global/asymmetry") - profile["ratio"].as_f64().unwrap()).abs() < 2e-5,
            "ratio {}",
            value("global/asymmetry")
        );
        assert!((value("phase/reference/width") - 0.35).abs() < 2e-5);
        assert!((value("global/zero") - profile["zero"].as_f64().unwrap()).abs() < 2e-5);
        assert!(result.rwp_pct < 0.001, "{}", result.rwp_pct);
        let phase = serde_json::to_value(&result.phases[0]).unwrap();
        for key in ["size_a", "size_sigma_a", "size_001_a", "size_001_sigma_a"] {
            assert!(phase[key].is_null());
        }
    }
    let mut old = request();
    old.refinement = Some(RefinementRecipe::default());
    old.refinement
        .as_mut()
        .unwrap()
        .overrides
        .push(ParameterOverride {
            id: "global/asymmetry".into(),
            value: Some(1.),
            refine: Some(false),
            lower: None,
            upper: None,
        });
    assert!(calculate(old, |_| {}).is_err());
}

#[test]
fn explicit_voigt_requires_control_and_instrument_and_preserves_legacy_replay() {
    use apio_xrd::profile::ProfileModel;
    let mut invalid = request();
    invalid.settings.profile_model = Some(ProfileModel::Voigt);
    invalid.refinement = None;
    assert!(
        apio_xrd::validate(&invalid)
            .unwrap_err()
            .to_string()
            .contains("XRD_PROFILE_REQUIRES_CONTROL")
    );
    invalid.refinement = Some(RefinementRecipe::default());
    invalid.settings.instrument = None;
    assert!(
        apio_xrd::validate(&invalid)
            .unwrap_err()
            .to_string()
            .contains("XRD_PROFILE_INSTRUMENT")
    );
    let mut original = request();
    original.settings.instrument = Some([0., 0., 0.04]);
    let source = original.x.clone();
    let observations = original.y.clone();
    let before = calculate(original, |_| {}).unwrap();
    let mut selected = request();
    selected.refinement = Some(RefinementRecipe::default());
    selected.settings.instrument = Some([0., 0., 0.04]);
    selected.settings.profile_model = Some(ProfileModel::Voigt);
    let result = calculate(selected, |_| {}).unwrap();
    assert_eq!(result.engine_version, "apio-xrd-4");
    assert_eq!(result.x, source);
    assert_eq!(result.observed, observations);
    assert_eq!(
        result.refinement.unwrap().warm_start,
        "voigt-pattern-search-v1"
    );
    assert!(result.calculated.iter().all(|v| v.is_finite()));
    assert_ne!(before.calculated, result.calculated);
    let mut again = request();
    again.settings.instrument = Some([0., 0., 0.04]);
    assert_eq!(
        before.calculated,
        calculate(again, |_| {}).unwrap().calculated
    );
}

#[test]
fn voigt_rejects_negative_neighbor_variance_but_allows_positive_high_angle_support() {
    let mut r = request();
    r.refinement = Some(RefinementRecipe::default());
    r.settings.profile_model = Some(apio_xrd::profile::ProfileModel::Voigt);
    r.settings.min_angle = 20.;
    r.settings.max_angle = 30.;
    r.settings.instrument = Some([0., 1., -0.16]);
    assert!(apio_xrd::validate(&r).is_err());
    r.settings.instrument = Some([0., 0., 0.04]);
    r.settings.max_angle = 170.;
    assert!(apio_xrd::validate(&r).is_ok());
}

#[test]
fn voigt_recovers_known_width_from_an_independently_generated_powder_profile() {
    let data: serde_json::Value = serde_json::from_str(include_str!(
        "../../../tests/fixtures/voigt-diffraction-reference.json"
    ))
    .unwrap();
    let mut r = request();
    r.x = serde_json::from_value(data["x"].clone()).unwrap();
    r.y = serde_json::from_value(data["y"].clone()).unwrap();
    r.settings.profile_model = Some(apio_xrd::profile::ProfileModel::Voigt);
    r.settings.instrument = Some([0., 0., 0.04]);
    for a in &mut r.settings.anchors.as_mut().unwrap().anchors {
        a.tolerance = 1e-6;
    }
    let specs = parameter_specs(ParameterRequest {
        phases: r.phases.clone(),
        settings: r.settings.clone(),
    })
    .unwrap();
    r.refinement = Some(RefinementRecipe {
        overrides: specs
            .into_iter()
            .filter(|p| p.id != "phase/reference/width")
            .map(|p| ParameterOverride {
                id: p.id,
                value: Some(p.value),
                refine: Some(false),
                lower: None,
                upper: None,
            })
            .collect(),
        ..RefinementRecipe::default()
    });
    let result = calculate(r, |_| {}).unwrap();
    let width = result
        .refinement
        .unwrap()
        .parameters
        .into_iter()
        .find(|p| p.spec.id == "phase/reference/width")
        .unwrap()
        .spec
        .value;
    assert!(
        (width - data["width"].as_f64().unwrap()).abs() < 1e-6,
        "{width}"
    );
    assert!(result.rwp_pct < 0.0001, "{}", result.rwp_pct);
}
fn phases() -> Vec<CifInput> {
    vec![CifInput {
        id: "reference".into(),
        name: "Reference".into(),
        text: include_str!("fixtures/simple-cubic.cif").into(),
    }]
}

#[test]
fn inspection_validates_settings_without_fabricated_scan_endpoints() {
    let mut s = settings();
    s.min_angle = 5.3;
    s.max_angle = 57.95;
    assert!(
        !parameter_specs(ParameterRequest {
            phases: phases(),
            settings: s.clone()
        })
        .unwrap()
        .is_empty()
    );
    s.wavelength = 0.;
    assert!(
        parameter_specs(ParameterRequest {
            phases: phases(),
            settings: s
        })
        .is_err()
    );
}
// Analytic simple-cubic carbon, independent enumeration and IT92 coefficients.
fn request() -> FitRequest {
    let mut multiplicity = std::collections::BTreeMap::<i32, usize>::new();
    for h in -6..=6 {
        for k in -6..=6 {
            for l in -6..=6 {
                let n = h * h + k * k + l * l;
                if n > 0 && n <= 30 {
                    *multiplicity.entry(n).or_default() += 1;
                }
            }
        }
    }
    let x: Vec<_> = (0..1201).map(|i| 10. + i as f64 * 0.05).collect();
    let mut y = vec![50.; x.len()];
    for (n, m) in multiplicity {
        let s2 = n as f64 / 100.;
        let sin_theta = 1.5406 * (n as f64).sqrt() / 10.;
        if sin_theta >= 1. {
            continue;
        }
        let theta = sin_theta.asin();
        let center = 2. * theta.to_degrees();
        let width = 0.35 / theta.cos();
        let f = 2.31 * (-20.8439 * s2).exp()
            + 1.02 * (-10.2075 * s2).exp()
            + 1.5886 * (-0.5687 * s2).exp()
            + 0.865 * (-51.6512 * s2).exp()
            + 0.2156;
        let area = 0.1 * m as f64 * f * f * (1. + (2. * theta).cos().powi(2))
            / (sin_theta * sin_theta * theta.cos());
        for (i, &v) in x.iter().enumerate() {
            if (v - center).abs() <= 8. * width {
                let z = (v - center) / width;
                y[i] += area / width
                    * (0.55
                        * (4. * std::f64::consts::LN_2 / std::f64::consts::PI).sqrt()
                        * (-4. * std::f64::consts::LN_2 * z * z).exp()
                        + 0.45 * 2. / std::f64::consts::PI / (1. + 4. * z * z));
            }
        }
    }
    let mut settings = settings();
    settings.background_flex = 0.;
    settings.anchors = Some(apio_xrd::background::AnchorSet {
        anchors: [10., 30., 50., 70.]
            .into_iter()
            .map(|x| apio_xrd::background::Anchor::new(x, 50., 0.01))
            .collect(),
        reviewed: true,
        source: "independently specified synthetic background".into(),
        independent_of_profile: true,
    });
    FitRequest {
        x,
        y,
        weights: None,
        phases: phases(),
        settings,
        refinement: None,
    }
}
#[test]
fn parameter_ids_are_physical_and_stable_across_rename_and_order() {
    let first = parameter_specs(ParameterRequest {
        phases: phases(),
        settings: settings(),
    })
    .unwrap();
    assert!(
        first
            .iter()
            .any(|p| p.id == "phase/reference/cell/a=b=c" && p.unit == "Å" && p.value == 5.)
    );
    let mut renamed = phases();
    renamed[0].name = "A long translated display name".into();
    let second = parameter_specs(ParameterRequest {
        phases: renamed,
        settings: settings(),
    })
    .unwrap();
    assert_eq!(
        first.iter().map(|p| &p.id).collect::<Vec<_>>(),
        second.iter().map(|p| &p.id).collect::<Vec<_>>()
    );
    let mut inputs = phases();
    inputs.push(CifInput {
        id: "silicon".into(),
        name: "Second phase".into(),
        text: inputs[0].text.replace("C1 C", "Si1 Si"),
    });
    let mut before = parameter_specs(ParameterRequest {
        phases: inputs.clone(),
        settings: settings(),
    })
    .unwrap()
    .into_iter()
    .map(|p| p.id)
    .collect::<Vec<_>>();
    inputs.reverse();
    let mut after = parameter_specs(ParameterRequest {
        phases: inputs,
        settings: settings(),
    })
    .unwrap()
    .into_iter()
    .map(|p| p.id)
    .collect::<Vec<_>>();
    before.sort();
    after.sort();
    assert_eq!(before, after);
}
#[test]
fn optional_engine_preserves_raw_data_and_honors_a_fixed_cell() {
    let original = request();
    let x = original.x.clone();
    let y = original.y.clone();
    let old = calculate(original, |_| {}).unwrap();
    assert_eq!(old.engine_version, "apio-xrd-1");
    assert!(old.refinement.is_none());
    assert!(
        serde_json::to_value(&old)
            .unwrap()
            .get("refinement")
            .is_none()
    );
    let mut new = request();
    new.refinement = Some(RefinementRecipe {
        overrides: vec![ParameterOverride {
            id: "phase/reference/cell/a=b=c".into(),
            value: Some(5.),
            refine: Some(false),
            ..Default::default()
        }],
        links: vec![ParameterLink {
            target: "global/zero".into(),
            source: "phase/reference/width".into(),
            factor: 0.,
            offset: 0.,
        }],
        ..Default::default()
    });
    let result = calculate(new, |_| {}).unwrap();
    assert_eq!(result.engine_version, "apio-xrd-2");
    assert_eq!(result.x, x);
    assert_eq!(result.observed, y);
    assert_eq!(result.phases[0].cell.a, 5.);
    assert_eq!(result.phases[0].cell.b, 5.);
    assert!(
        result.rwp_pct < 0.1,
        "new Rwp {}, legacy {}, parameters {}",
        result.rwp_pct,
        old.rwp_pct,
        serde_json::to_string(&result.refinement).unwrap()
    );
    let report = result.refinement.unwrap();
    assert_eq!(report.independent_ids, vec!["phase/reference/width"]);
    assert!(
        (report
            .parameters
            .iter()
            .find(|p| p.spec.id == "phase/reference/width")
            .unwrap()
            .spec
            .value
            - 0.35)
            .abs()
            < 1e-5
    );
    assert_eq!(
        report
            .parameters
            .iter()
            .find(|p| p.spec.id == "global/zero")
            .unwrap()
            .state,
        "linked"
    );
    assert_eq!(report.rank, 1);
    assert!(report.evaluations > 0);
    assert_eq!(result.phases[0].cell_sigma, [None; 6]);
}
#[test]
fn unknown_versions_and_stale_parameter_ids_fail_explicitly() {
    let mut r = request();
    r.refinement = Some(RefinementRecipe {
        version: 99,
        ..Default::default()
    });
    assert!(
        calculate(r, |_| {})
            .err()
            .unwrap()
            .to_string()
            .contains("XRD_RECIPE_VERSION")
    );
    let mut r = request();
    r.refinement = Some(RefinementRecipe {
        overrides: vec![ParameterOverride {
            id: "removed/phase".into(),
            ..Default::default()
        }],
        ..Default::default()
    });
    assert!(
        calculate(r, |_| {})
            .err()
            .unwrap()
            .to_string()
            .contains("XRD_PARAMETER_UNKNOWN")
    );
}

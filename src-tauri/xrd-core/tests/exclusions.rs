use apio_xrd::exclusions::{apply_weights, validate_ranges};
use apio_xrd::parameters::ParameterOverride;
use apio_xrd::refinement::RefinementRecipe;
use apio_xrd::{CifInput, FitRequest, Settings, calculate, validate};

fn request() -> FitRequest {
    let x: Vec<_> = (0..1201).map(|i| 10. + i as f64 * 0.05).collect();
    let y = x
        .iter()
        .map(|x| {
            50. + 300. * (-((x - 17.72) / 0.18).powi(2)).exp()
                + 200. * (-((x - 25.16) / 0.18).powi(2)).exp()
                + 160. * (-((x - 30.95) / 0.18).powi(2)).exp()
        })
        .collect();
    FitRequest {
        x,
        y,
        weights: None,
        phases: vec![CifInput {
            id: "reference".into(),
            name: "Hypothetical cubic carbon".into(),
            text: include_str!("fixtures/simple-cubic.cif").into(),
        }],
        settings: Settings {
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
            excluded_ranges: vec![[24., 26.], [40., 42.]],
        },
        refinement: Some(RefinementRecipe {
            version: 1,
            algorithm: "bounded-lm-v1".into(),
            overrides: vec![
                ParameterOverride {
                    id: "phase/reference/cell/a=b=c".into(),
                    value: Some(5.),
                    refine: Some(false),
                    ..Default::default()
                },
                ParameterOverride {
                    id: "global/zero".into(),
                    value: Some(0.),
                    refine: Some(false),
                    ..Default::default()
                },
            ],
            links: vec![],
        }),
    }
}

#[test]
fn intervals_are_inclusive_canonical_and_bounded() {
    let mut weights = vec![2.; 7];
    let x = [0., 1., 2., 3., 4., 5., 6.];
    assert_eq!(
        apply_weights(&x, &mut weights, &[[1., 2.], [4., 5.]]).unwrap(),
        4
    );
    assert_eq!(weights, vec![2., 0., 0., 2., 0., 0., 2.]);
    for ranges in [
        vec![[3., 2.]],
        vec![[2., 2.]],
        vec![[f64::NAN, 3.]],
        vec![[-1., 2.]],
        vec![[1., 171.]],
        vec![[3., 4.], [1., 2.]],
        vec![[1., 3.], [3., 5.]],
        vec![[1., 4.], [2., 5.]],
        vec![[1., 2.]; 65],
    ] {
        assert!(validate_ranges(&ranges).is_err(), "{ranges:?}");
    }
    let x: Vec<_> = (0..200000).map(|i| i as f64 * 0.0008).collect();
    let mut w = vec![1.; x.len()];
    let ranges: Vec<_> = (0..64)
        .map(|i| [i as f64 * 2., i as f64 * 2. + 1.])
        .collect();
    let excluded = apply_weights(&x, &mut w, &ranges).unwrap();
    assert_eq!(excluded, w.iter().filter(|&&w| w == 0.).count());
    assert!(excluded > 0);
    assert_eq!(w.len(), 200000);
}

#[test]
fn masked_observations_do_not_change_background_or_refinement_and_are_preserved() {
    let r = request();
    let before = calculate(r, |_| {}).unwrap();
    let mut r = request();
    for (x, y) in r.x.iter().zip(&mut r.y) {
        if (24. ..=26.).contains(x) || (40. ..=42.).contains(x) {
            *y += 10000.;
        }
    }
    let observed = r.y.clone();
    let after = calculate(r, |_| {}).unwrap();
    assert_eq!(after.engine_version, "apio-xrd-3");
    assert_eq!(
        after.refinement.as_ref().unwrap().warm_start,
        "masked-pattern-search-v1"
    );
    assert_eq!(before.calculated, after.calculated);
    assert_eq!(before.background, after.background);
    assert_eq!(
        before
            .refinement
            .as_ref()
            .unwrap()
            .parameters
            .iter()
            .map(|p| p.spec.value)
            .collect::<Vec<_>>(),
        after
            .refinement
            .as_ref()
            .unwrap()
            .parameters
            .iter()
            .map(|p| p.spec.value)
            .collect::<Vec<_>>()
    );
    assert_eq!(after.observed, observed);
    assert_eq!(after.x.len(), 1201);
    assert!(after.calculated.iter().all(|v| v.is_finite()));
    let summary = after.exclusions.unwrap();
    assert_eq!(summary.excluded_count, 82);
    assert_eq!(summary.included_count, 1119);
    assert_eq!(after.weights.iter().filter(|&&w| w == 0.).count(), 82);
}

#[test]
fn exclusions_require_controlled_refinement_and_sufficient_training_signal() {
    let mut r = request();
    r.refinement = None;
    assert!(
        validate(&r)
            .unwrap_err()
            .to_string()
            .contains("XRD_EXCLUSION_REQUIRES_CONTROL")
    );
    let mut r = request();
    r.settings.excluded_ranges = vec![[10., 69.]];
    assert!(validate(&r).unwrap_err().to_string().contains("XRD_RANGE"));
    let mut r = request();
    for (x, y) in r.x.iter().zip(&mut r.y) {
        if !((24. ..=26.).contains(x) || (40. ..=42.).contains(x)) {
            *y = 0.;
        }
    }
    assert!(
        validate(&r)
            .unwrap_err()
            .to_string()
            .contains("XRD_INTENSITY")
    );
}

#[test]
fn sparse_training_survives_coarse_sampling() {
    let mut r = request();
    r.x = (0..6001).map(|i| 10. + i as f64 * 0.01).collect();
    r.y =
        r.x.iter()
            .map(|x| 50. + 300. * (-((x - 17.72) / 0.18).powi(2)).exp())
            .collect();
    r.settings.excluded_ranges = vec![[10., r.x[750]], [r.x[791], 70.]];
    r.settings.background_flex = 0.;
    r.settings.anchors = Some(apio_xrd::background::AnchorSet {
        anchors: [10., 25., 40., 55., 70.]
            .map(|x| apio_xrd::background::Anchor::new(x, 50., 1.))
            .to_vec(),
        reviewed: true,
        source: "independently specified flat synthetic background".into(),
        independent_of_profile: true,
    });
    //40 training points remain around the actual first peak; coarse stride would lose most.
    let result = calculate(r, |_| {}).unwrap();
    assert_eq!(result.exclusions.unwrap().included_count, 40);
    assert!(result.calculated.iter().all(|v| v.is_finite()));
}

#[test]
fn wpd_uses_the_same_exclusions_as_the_structural_fit() {
    let mut r = request();
    r.settings.wpd = true;
    let before = calculate(r, |_| {}).unwrap();
    let mut r = request();
    r.settings.wpd = true;
    for (x, y) in r.x.iter().zip(&mut r.y) {
        if (24. ..=26.).contains(x) || (40. ..=42.).contains(x) {
            *y += 5000.;
        }
    }
    let after = calculate(r, |_| {}).unwrap();
    assert_eq!(
        before.wpd.as_ref().unwrap().profile,
        after.wpd.as_ref().unwrap().profile
    );
    assert_eq!(
        before.wpd.unwrap().summary.rwp_pct,
        after.wpd.unwrap().summary.rwp_pct
    );
}

#[test]
fn interval_between_observations_keeps_masked_method_provenance() {
    let mut r = request();
    r.settings.excluded_ranges = vec![[24.011, 24.019]];
    let result = calculate(r, |_| {}).unwrap();
    assert_eq!(result.engine_version, "apio-xrd-3");
    assert_eq!(result.exclusions.unwrap().excluded_count, 0);
    assert_eq!(
        result.refinement.as_ref().unwrap().warm_start,
        "masked-pattern-search-v1"
    );
    assert!(
        result
            .notes
            .iter()
            .any(|note| note.contains("masked-pattern-search-v1"))
    );
}

#[test]
fn masked_wire_roundtrip_preserves_float64_source_and_boundaries_without_changing_legacy_json() {
    let mut r = request();
    r.x[82] = 14.100000000000001;
    r.y[82] = 34.800000000000004;
    r.y[0] = -0.;
    r.weights = Some(vec![1.0000000000000002; r.x.len()]);
    r.settings.min_angle = 10.000000000000002;
    r.settings.excluded_ranges = vec![[14.100000000000001, 14.350000000000001]];
    let text = serde_json::to_string(&r).unwrap();
    assert!(
        text.contains("\"14.100000000000001\""),
        "masked vectors must use precise decimal strings"
    );
    let next: FitRequest = serde_json::from_str(&text).unwrap();
    assert_eq!(next.x, r.x);
    assert_eq!(next.y, r.y);
    assert_eq!(next.settings.min_angle, r.settings.min_angle);
    assert_eq!(next.settings.excluded_ranges, r.settings.excluded_ranges);
    assert_eq!(next.y[0].to_bits(), r.y[0].to_bits());
    assert_eq!(next.weights, r.weights);
    let again: FitRequest = serde_json::from_str(&serde_json::to_string(&next).unwrap()).unwrap();
    assert_eq!(again.x, r.x);
    let ipc: FitRequest = serde_json::from_value(serde_json::to_value(&r).unwrap()).unwrap();
    assert_eq!(ipc.x, r.x);
    assert_eq!(ipc.settings.excluded_ranges, r.settings.excluded_ranges);
    r.settings.excluded_ranges.clear();
    let legacy = serde_json::to_string(&r).unwrap();
    assert!(
        !legacy.contains("\"14.100000000000001\""),
        "legacy numeric transport must remain unchanged"
    );
}

#[test]
fn reflection_statistics_ignore_excluded_observations_and_require_five_effective_points() {
    use apio_xrd::{
        crystal::Phase,
        fit::{Options, check_reflections},
        scan::{Radiation, Scan},
    };
    let r = request();
    let phase =
        Phase::read_text(std::path::Path::new("reference.cif"), &r.phases[0].text, 1.).unwrap();
    let opt = Options {
        max_phases: 1,
        beam: 4,
        min_angle: 10.,
        max_angle: 70.,
        background: 3.,
        anchored_background: true,
        background_flex: 0.,
        cell_range: 0.04,
        zero_range: 0.15,
        layered: false,
        profile_model: None,
        fcj_geometry: None,
        instrument: None,
    };
    let mut scan = Scan {
        bank: None,
        weights: vec![1.; r.x.len()],
        fixed_background: None,
        x: r.x,
        y: r.y,
        radiation: Radiation {
            wavelengths_a: vec![1.5406],
            relative_intensity: vec![1.],
            source: "synthetic".into(),
        },
        meta: Default::default(),
        background_anchors: Some(apio_xrd::background::AnchorSet {
            anchors: [10., 25., 40., 55., 70.]
                .map(|x| apio_xrd::background::Anchor::new(x, 50., 1.))
                .to_vec(),
            reviewed: true,
            source: "independently specified baseline".into(),
            independent_of_profile: true,
        }),
    };
    let phases = [phase];
    for (x, w) in scan.x.iter().zip(&mut scan.weights) {
        if (17.85..=18.35).contains(x) {
            *w = 0.;
        }
    }
    let before = check_reflections(&scan, &phases, opt, &[0], 0).unwrap();
    assert!(
        before
            .windows
            .iter()
            .any(|w| (w.center_deg - 17.7).abs() < 0.1)
    );
    let mut changed = scan.clone();
    for (y, w) in changed.y.iter_mut().zip(&changed.weights) {
        if *w == 0. {
            *y += 10000.;
        }
    }
    let after = check_reflections(&changed, &phases, opt, &[0], 0).unwrap();
    assert_eq!(
        serde_json::to_value(&before).unwrap(),
        serde_json::to_value(&after).unwrap()
    );
    for window in &before.windows {
        let count = scan
            .x
            .iter()
            .zip(&scan.weights)
            .filter(|(x, w)| **w > 0. && (window.range_deg[0]..=window.range_deg[1]).contains(x))
            .count();
        assert_eq!(window.points, count);
    }
    let center = before
        .windows
        .iter()
        .find(|w| (w.center_deg - 17.7).abs() < 0.1)
        .unwrap()
        .center_deg;
    for (x, w) in scan.x.iter().zip(&mut scan.weights) {
        if (x - center).abs() <= 0.75 && (x - center).abs() > 0.06 {
            *w = 0.;
        }
    }
    let sparse = check_reflections(&scan, &phases, opt, &[0], 0).unwrap();
    assert!(
        sparse
            .windows
            .iter()
            .all(|w| (w.center_deg - center).abs() > 0.1)
    );
}

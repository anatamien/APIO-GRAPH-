use apio_xrd::profile::{split_voigt, voigt};

#[test]
fn split_voigt_matches_independent_reference_and_reciprocal_reflection() {
    let data: serde_json::Value = serde_json::from_str(include_str!(
        "../../../tests/fixtures/split-voigt-profile-reference.json"
    ))
    .unwrap();
    for row in data["cases"].as_array().unwrap() {
        let n = |k: &str| row[k].as_str().unwrap().parse::<f64>().unwrap();
        let value = split_voigt(n("x"), n("g"), n("l"), n("r")).unwrap();
        assert!((value / n("value") - 1.).abs() < 4e-12, "{row}: {value}");
        let reverse = split_voigt(-n("x"), n("g"), n("l"), 1. / n("r")).unwrap();
        assert!((value - reverse).abs() < 2e-14 * value);
        if n("r") == 1. {
            assert_eq!(
                value.to_bits(),
                voigt(n("x"), n("g"), n("l")).unwrap().to_bits()
            );
        }
    }
}

#[test]
fn split_voigt_has_unit_area_continuity_and_expected_half_width_ratio() {
    for r in [0.25_f64, 0.5, 1., 2., 4.] {
        let sl = 1. / r.sqrt();
        let sr = r.sqrt();
        for (g, l) in [(0.2, 0.), (0., 0.3), (0.2, 0.3)] {
            // Integrate via x=tan(t): includes the complete real line, including
            // the finite transformed limits of Lorentzian-containing tails.
            let steps = 40000;
            let dt = std::f64::consts::PI / steps as f64;
            let area: f64 = (0..steps)
                .map(|i| {
                    let t = -std::f64::consts::FRAC_PI_2 + (i as f64 + 0.5) * dt;
                    split_voigt(t.tan(), g, l, r).unwrap() / t.cos().powi(2) * dt
                })
                .sum();
            assert!((area - 1.).abs() < 2e-8, "{r} {g} {l}: {area}");
            let height = split_voigt(0., g, l, r).unwrap();
            assert!((split_voigt(-1e-10, g, l, r).unwrap() / height - 1.).abs() < 1e-8);
            assert!((split_voigt(1e-10, g, l, r).unwrap() / height - 1.).abs() < 1e-8);
            let mut a = 0.;
            let mut b = 2.;
            for _ in 0..60 {
                let m = (a + b) / 2.;
                if voigt(m, g, l).unwrap() > voigt(0., g, l).unwrap() / 2. {
                    a = m;
                } else {
                    b = m;
                }
            }
            let half = (a + b) / 2.;
            assert!((split_voigt(-half * sl, g, l, r).unwrap() / height - 0.5).abs() < 1e-12);
            assert!((split_voigt(half * sr, g, l, r).unwrap() / height - 0.5).abs() < 1e-12);
        }
    }
    for r in [f64::NAN, f64::INFINITY, 0., 0.249, 4.001] {
        assert!(split_voigt(0., 0.2, 0.3, r).is_err());
    }
}

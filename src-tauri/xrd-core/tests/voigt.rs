use apio_xrd::profile::{gaussian, lorentzian, voigt};

#[test]
fn voigt_matches_independent_high_precision_densities_and_component_limits() {
    let data: serde_json::Value = serde_json::from_str(include_str!(
        "../../../tests/fixtures/voigt-profile-reference.json"
    ))
    .unwrap();
    for row in data["cases"].as_array().unwrap() {
        let n = |k: &str| row[k].as_str().unwrap().parse::<f64>().unwrap();
        let value = voigt(n("x"), n("g"), n("l")).unwrap();
        let reference = n("value");
        assert!((value / reference - 1.).abs() < 3e-12, "{row}: {value}");
        assert_eq!(value, voigt(-n("x"), n("g"), n("l")).unwrap());
    }
    for h in [1e-10, 0.1, 1., 1e10] {
        for u in [0., 0.5, 2., 100.] {
            assert_eq!(voigt(u * h, h, 0.).unwrap(), gaussian(u * h, h).unwrap());
            assert_eq!(voigt(u * h, 0., h).unwrap(), lorentzian(u * h, h).unwrap());
            let a = voigt(u, 0.3, 0.7).unwrap();
            let b = voigt(u * h, 0.3 * h, 0.7 * h).unwrap() * h;
            assert!((a - b).abs() <= 1e-13 * a.max(1e-300));
        }
    }
}

#[test]
fn voigt_finite_window_area_matches_independent_cdf_convolution() {
    let data: serde_json::Value = serde_json::from_str(include_str!(
        "../../../tests/fixtures/voigt-profile-reference.json"
    ))
    .unwrap();
    for row in data["areas"].as_array().unwrap() {
        let n = |k: &str| row[k].as_str().unwrap().parse::<f64>().unwrap();
        let half = n("half");
        let steps = 20000;
        let dx = 2. * half / steps as f64;
        let sum: f64 = (0..=steps)
            .map(|i| {
                let weight = if i == 0 || i == steps {
                    1.
                } else if i % 2 == 0 {
                    2.
                } else {
                    4.
                };
                weight * voigt(-half + i as f64 * dx, n("g"), n("l")).unwrap()
            })
            .sum();
        assert!((sum * dx / 3. - n("value")).abs() < 1e-10, "{row}");
    }
}

#[test]
fn voigt_rejects_nonphysical_or_unrepresentable_values() {
    for (x, g, l) in [
        (0., 0., 0.),
        (0., -1., 1.),
        (0., 1., -1.),
        (f64::NAN, 1., 1.),
        (0., f64::INFINITY, 1.),
        (0., 1., f64::NAN),
        (0., 1e-320, 1e-320),
    ] {
        assert!(voigt(x, g, l).is_err());
    }
}

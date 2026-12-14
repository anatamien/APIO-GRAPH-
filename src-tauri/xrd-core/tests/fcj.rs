use apio_xrd::fcj::{Geometry, GeometryModel, Kernel};
use apio_xrd::profile::voigt;

fn geometry(s: f64, h: f64) -> Geometry {
    Geometry {
        model: GeometryModel::ParallelRectangular,
        radius_mm: 200.,
        sample_height_mm: 400. * s,
        detector_height_mm: 400. * h,
    }
}

#[test]
fn physical_geometry_preserves_exact_float_bits_across_typed_json_hops() {
    let g = Geometry {
        model: GeometryModel::ParallelRectangular,
        radius_mm: 200.00000000000003,
        sample_height_mm: 4.000000000000001,
        detector_height_mm: 2.0000000000000004,
    };
    let value = serde_json::to_value(g).unwrap();
    assert!(value["radius_mm"].is_string());
    let first: Geometry = serde_json::from_value(value).unwrap();
    let text = serde_json::to_string(&first).unwrap();
    let next: Geometry = serde_json::from_str(&text).unwrap();
    assert_eq!(next.radius_mm.to_bits(), g.radius_mm.to_bits());
    assert_eq!(
        next.sample_height_mm.to_bits(),
        g.sample_height_mm.to_bits()
    );
    assert_eq!(
        next.detector_height_mm.to_bits(),
        g.detector_height_mm.to_bits()
    );
}

#[test]
fn physical_fcj_matches_independent_angular_integrals() {
    let data: serde_json::Value = serde_json::from_str(include_str!(
        "../../../tests/fixtures/fcj-profile-reference.json"
    ))
    .unwrap();
    for row in data["cases"].as_array().unwrap() {
        let n = |k: &str| row[k].as_f64().unwrap();
        let k = Kernel::new(n("b"), 0., n("g"), n("l"), geometry(n("s"), n("h"))).unwrap();
        let value = k.density(n("b") + n("x")).unwrap();
        let reference = n("value");
        let peak = voigt(0., n("g"), n("l")).unwrap();
        assert!((value - reference).abs() < 4e-10 * peak, "{row}: {value}");
    }
    for row in data["high_precision_cases"].as_array().unwrap() {
        let n = |k: &str| row[k].as_str().unwrap().parse::<f64>().unwrap();
        let value = Kernel::new(n("b"), 0., n("g"), n("l"), geometry(n("s"), n("h")))
            .unwrap()
            .density(n("b") + n("x"))
            .unwrap();
        assert!((value / n("value") - 1.).abs() < 3e-11, "{row}: {value}");
    }
}

#[test]
fn physical_fcj_finite_differences_stay_accurate_at_quadrature_order_changes() {
    let data: serde_json::Value = serde_json::from_str(include_str!(
        "../../../tests/fixtures/fcj-profile-reference.json"
    ))
    .unwrap();
    for row in data["derivatives"].as_array().unwrap() {
        let n = |k: &str| row[k].as_f64().unwrap();
        let value = |width| {
            Kernel::new(n("b"), 0., n("g"), width, geometry(n("s"), n("h")))
                .unwrap()
                .density(n("b") + n("x"))
                .unwrap()
        };
        let derivative = (value(n("l") + n("step")) - value(n("l") - n("step"))) / (2. * n("step"));
        assert!(
            (derivative - n("derivative")).abs() < 3e-6 * n("derivative").abs().max(1.),
            "{row}: {derivative}"
        );
    }
}

#[test]
fn physical_fcj_limits_normalization_direction_and_post_geometry_zero() {
    for b in [5., 45., 90., 135., 174.] {
        for x in [-1., -0., 0.1, 1.] {
            let k = Kernel::new(b, 0.07, 0.2, 0.3, geometry(0., 0.)).unwrap();
            assert_eq!(
                k.density(x).unwrap().to_bits(),
                voigt(x - (b + 0.07), 0.2, 0.3).unwrap().to_bits()
            );
        }
    }
    for x in [-1., 0., 0.2, 2.] {
        assert_eq!(
            Kernel::new(90., 0., 0.2, 0.3, geometry(0.01, 0.02))
                .unwrap()
                .density(x)
                .unwrap(),
            voigt(x - 90., 0.2, 0.3).unwrap()
        );
    }
    for (s, h) in [(0.01, 0.02), (0.02, 0.01), (0., 0.02), (0.01, 0.01)] {
        let lo = Kernel::new(5., 0., 0.05, 0.1, geometry(s, h)).unwrap();
        let hi = Kernel::new(175., 0., 0.05, 0.1, geometry(s, h)).unwrap();
        let shifted = Kernel::new(5., 0.1, 0.05, 0.1, geometry(s, h)).unwrap();
        for x in [-0.3, -0.05, 0., 0.05, 0.3] {
            let value = lo.density(5. + x).unwrap();
            assert!((value - hi.density(175. - x).unwrap()).abs() < 1e-10 * value.max(1.));
            assert!((value - shifted.density(5.1 + x).unwrap()).abs() < 1e-11 * value.max(1.));
        }
        assert!(lo.density(4.95).unwrap() > lo.density(5.05).unwrap());
        let steps = 40000;
        let dt = std::f64::consts::PI / steps as f64;
        let area: f64 = (0..steps)
            .map(|i| {
                let t = -std::f64::consts::FRAC_PI_2 + (i as f64 + 0.5) * dt;
                lo.density(5. + t.tan()).unwrap() / t.cos().powi(2) * dt
            })
            .sum();
        assert!((area - 1.).abs() < 2e-8, "{s} {h} {area}");
    }
}

#[test]
fn physical_fcj_rejects_bad_geometry_or_unsupported_resolution() {
    for b in [0., 180., f64::NAN] {
        assert!(Kernel::new(b, 0., 0.2, 0.3, geometry(0.01, 0.01)).is_err());
    }
    assert!(
        Kernel::new(1., 0., 0.2, 0.3, geometry(0.02, 0.02))
            .unwrap_err()
            .to_string()
            .contains("XRD_FCJ_DOMAIN")
    );
    assert!(
        Kernel::new(5., 0., 1e-7, 1e-7, geometry(0.02, 0.02))
            .unwrap_err()
            .to_string()
            .contains("XRD_FCJ_RESOLUTION")
    );
    let mut g = geometry(0.01, 0.01);
    g.radius_mm = 0.;
    assert!(g.ratios().is_err());
    assert!(geometry(0.03, 0.03).ratios().is_err());
    assert!(geometry(-0.01, 0.01).ratios().is_err());
    assert!((0.05_f64.atan().to_degrees() / apio_xrd::profile::MIN_SPECIMEN_WIDTH_DEG) < 64.);
}

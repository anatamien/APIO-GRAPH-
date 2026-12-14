use apio_xrd::profile::{
    caglioti_squared, gaussian, lorentzian, pseudo_voigt, tail_bound, tch, validate_caglioti,
};

#[test]
fn normalized_profiles_have_exact_half_maximum_and_area_fraction_convention() {
    for h in [0.001, 0.2, 2., 20.] {
        let g = gaussian(0., h).unwrap();
        let l = lorentzian(0., h).unwrap();
        assert!((g * h - 0.9394372786996513).abs() < 2e-15);
        assert!((l * h - std::f64::consts::FRAC_2_PI).abs() < 2e-15);
        assert!((gaussian(h / 2., h).unwrap() / g - 0.5).abs() < 1e-14);
        assert!((lorentzian(h / 2., h).unwrap() / l - 0.5).abs() < 1e-14);
        for eta in [0., 0.3, 1.] {
            let density = pseudo_voigt(0., h, eta).unwrap();
            assert!((density - ((1. - eta) * g + eta * l)).abs() < g * 1e-14);
        }
    }
    assert!((tail_bound(8., 1., 1.).unwrap() - 0.03973704861108168).abs() < 1e-14);
    assert_eq!(tail_bound(0., 1., 0.5).unwrap(), 1.);
}

#[test]
fn tch_limits_scaling_and_extreme_offsets_are_bounded() {
    assert_eq!(tch(2., 0.).unwrap(), (2., 0.));
    assert_eq!(tch(0., 2.).unwrap(), (2., 1.));
    let (a, e) = tch(0.3, 0.7).unwrap();
    let (b, f) = tch(0.3e150, 0.7e150).unwrap();
    assert!((b / 1e150 - a).abs() < 1e-14);
    assert!((e - f).abs() < 1e-14);
    assert_eq!(gaussian(1e300, 1e-200).unwrap(), 0.);
    assert_eq!(lorentzian(1e300, 1e-200).unwrap(), 0.);
    for h in [0., -1., f64::INFINITY, f64::NAN] {
        assert!(gaussian(0., h).is_err());
    }
    assert!(tch(0., 0.).is_err());
    assert!(pseudo_voigt(0., 1., 1.01).is_err());
    assert!(gaussian(0., 1e-310).is_err());
}

#[test]
fn caglioti_domain_check_includes_the_interior_and_rejects_overflow() {
    let c = [0.012, -0.009, 0.008];
    validate_caglioti(c, [15., 140.], true).unwrap();
    assert!(caglioti_squared(c, 60.).unwrap() > 0.);
    assert!(validate_caglioti([1., -2., 0.99], [20., 140.], true).is_err());
    assert!(validate_caglioti([f64::MAX, f64::MAX, f64::MAX], [20., 170.], true).is_err());
    assert!(validate_caglioti([0., 0., 0.], [15., 140.], true).is_err());
    validate_caglioti([0., 0., 0.], [15., 140.], false).unwrap();
}
#[test]
fn lorentzian_retains_representable_tails_without_intermediate_overflow() {
    let expected = 1.5915494309189534e-121;
    let value = apio_xrd::profile::lorentzian(1e-40, 1e-200).unwrap();
    assert!((value / expected - 1.).abs() < 5e-13);
    let subnormal = apio_xrd::profile::lorentzian(1e10, 1e-300).unwrap();
    assert!(subnormal > 0. && (subnormal - 1.59e-321).abs() <= 1e-323);
}

use apio_xrd::{MAX_POINTS, profile::pseudo_voigt, split_pseudo_voigt::SplitPseudoVoigt};

fn close(value: f64, reference: f64) {
    assert!(
        value.is_finite() && (value - reference).abs() <= 2e-12 * reference.abs(),
        "got {value:e}, expected {reference:e}"
    );
}

#[test]
fn continuous_center_and_both_half_widths_follow_left_over_right() {
    for (h, a, l, r) in [
        (0.23, 0.42, 0.19, 0.82),
        (1.2, 2.4, 0.51, 0.28),
        (0.14, 8., 1., 0.),
    ] {
        let k = SplitPseudoVoigt::new(h, a, l, r).unwrap();
        let top = k.density(0.).unwrap();
        let low = h * a / (1. + a);
        let high = h / (1. + a);
        close(k.density(-low).unwrap(), top / 2.);
        close(k.density(high).unwrap(), top / 2.);
        close(k.density(-low * 1e-10).unwrap(), top);
        close(k.density(high * 1e-10).unwrap(), top);
        assert!(k.density(-2. * low).unwrap() < top / 2.);
        assert!(k.density(2. * high).unwrap() < top / 2.);
        let reflected = SplitPseudoVoigt::new(h, 1. / a, r, l).unwrap();
        for x in [-12., -0.07, 0., 0.35, 100.] {
            close(k.density(x).unwrap(), reflected.density(-x).unwrap());
        }
        close(
            k.interval_mass(-0.2, 1.3).unwrap(),
            reflected.interval_mass(-1.3, 0.2).unwrap(),
        );
    }
}

#[test]
fn symmetric_limits_use_area_not_peak_fraction() {
    for eta in [0., 0.25, 0.51, 1.] {
        let k = SplitPseudoVoigt::new(0.39, 1., eta, eta).unwrap();
        for x in [-0.74, -0.1, 0., 0.195, 1.5] {
            close(k.density(x).unwrap(), pseudo_voigt(x, 0.39, eta).unwrap());
        }
        close(k.interval_mass(-f64::MAX, 0.).unwrap(), 0.5);
        close(k.interval_mass(0., f64::MAX).unwrap(), 0.5);
    }
    let lorentz = SplitPseudoVoigt::new(2., 1., 1., 1.).unwrap();
    close(lorentz.interval_mass(-1., 1.).unwrap(), 0.5);
    let gaussian = SplitPseudoVoigt::new(2., 1., 0., 0.).unwrap();
    close(
        gaussian.interval_mass(8., 9.).unwrap(),
        2.270939368718542e-21,
    );
}

#[test]
fn asymmetric_batch_agrees_with_independent_piecewise_reference() {
    // Literal branches of Eq. 17, not another call to the normalized expression.
    let k = SplitPseudoVoigt::new(0.37, 2.4, 0.19, 0.82).unwrap();
    let x = [0., -3., -0.25, 0.03, 0.31, 5., 1e8, -0.25];
    let expected = [
        2.2045395373388623,
        0.0022744567855049577,
        1.1657262836193758,
        2.0592527557877944,
        0.18463252863394913,
        0.000788413375534954,
        1.971967122151492e-18,
        1.1657262836193758,
    ];
    let values = k.densities(&x).unwrap();
    assert_eq!(values.len(), x.len());
    for ((y, at), reference) in values.into_iter().zip(x).zip(expected) {
        close(y, reference);
        assert_eq!(y, k.density(at).unwrap());
    }
}

#[test]
fn interval_mass_matches_scipy_quadrature_without_grid_renormalization() {
    let k = SplitPseudoVoigt::new(0.37, 2.4, 0.19, 0.82).unwrap();
    // scipy.integrate.quad of the separate published branches, split at zero.
    for (lo, hi, reference) in [
        (-1.3, -0.02, 0.5931927199504621),
        (-0.39, 0.18, 0.8100178048882186),
        (0.137, 1.21, 0.114026229248533),
        (-f64::MAX, 0., 0.6528774020790393),
        (1e8, 1e8 + 1., 1.9719671024318212e-18),
        (0.1, 0.1_f64.next_up(), 1.6697954435777117e-17),
    ] {
        close(k.interval_mass(lo, hi).unwrap(), reference);
    }
    close(k.interval_mass(-f64::MAX, f64::MAX).unwrap(), 1.);
    close(
        k.interval_mass(-0.39, 0.).unwrap() + k.interval_mass(0., 0.18).unwrap(),
        k.interval_mass(-0.39, 0.18).unwrap(),
    );
    assert_eq!(k.interval_mass(0.3, 0.3).unwrap(), 0.);
}

#[test]
fn narrow_gaussian_wing_preserves_the_difference_of_two_tiny_tails() {
    // Independent 90-digit erfc differences at these exact f64 endpoints.
    let k = SplitPseudoVoigt::new(2., 1., 0., 0.).unwrap();
    close(
        k.interval_mass(28.826937810874796, 28.82698585577115)
            .unwrap(),
        1.5828750095209428e-255,
    );
    let k = SplitPseudoVoigt::new(
        5.411051875096351e-5,
        3.854738810872369,
        0.6149590075588185,
        0.,
    )
    .unwrap();
    close(
        k.interval_mass(0.0001114591759906444, 0.00011146084787828425)
            .unwrap(),
        1.9120508517553725e-35,
    );
}

#[test]
fn representable_tails_survive_extreme_scales() {
    let k = SplitPseudoVoigt::new(1e-200, 1., 1., 1.).unwrap();
    close(k.density(1e-40).unwrap(), 1.5915494309189534e-121);
    close(
        k.interval_mass(1e-40, 2e-40).unwrap(),
        7.957747154594767e-162,
    );
    let g = SplitPseudoVoigt::new(1e-200, 1., 0., 0.).unwrap();
    let x = 17e-200;
    close(g.density(x).unwrap(), pseudo_voigt(x, 1e-200, 0.).unwrap());
    assert!(g.density(x).unwrap() > 0.);
    assert_eq!(g.density(f64::MAX).unwrap(), 0.);
}

#[test]
fn invalid_inputs_and_out_of_domain_archive_etas_are_refused() {
    for x in [-1., 0., f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert!(SplitPseudoVoigt::new(x, 1., 0., 0.).is_err());
        assert!(SplitPseudoVoigt::new(1., x, 0., 0.).is_err());
    }
    for x in [
        -f64::EPSILON,
        1_f64.next_up(),
        1.19,
        2.57,
        f64::NAN,
        f64::INFINITY,
    ] {
        assert!(SplitPseudoVoigt::new(1., 1., x, 0.).is_err());
        assert!(SplitPseudoVoigt::new(1., 1., 0., x).is_err());
    }
    assert!(SplitPseudoVoigt::new(1e-310, 1., 1., 0.).is_err());
    assert!(SplitPseudoVoigt::new(1e-100, 1e-280, 0., 0.).is_err());
    let k = SplitPseudoVoigt::new(1., 1., 0.4, 0.7).unwrap();
    assert!(k.density(f64::NAN).is_err());
    assert!(k.densities(&[0., f64::INFINITY]).is_err());
    assert!(k.densities(&vec![0.; MAX_POINTS + 1]).is_err());
    assert!(k.interval_mass(1., 0.).is_err());
    assert!(k.interval_mass(f64::NEG_INFINITY, 1.).is_err());
    assert!(k.interval_mass(1., f64::NAN).is_err());
}

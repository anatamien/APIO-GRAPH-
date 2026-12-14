//! Synthetic oracles independent of the fit/profile summation path.
use super::v1::*;
use crate::crystal::{
    Cell,
    factors::{self, ExpandedAtom},
};
use std::f64::consts::{LN_2, PI};

const G: Geometry = Geometry {
    wavelength_a: 2.,
    gaussian_fwhm_deg: 0.2,
    lorentzian_fwhm_deg: 0.,
};
const S: PreparedStick = PreparedStick { q2: 0.25, area: 3. };
const H: [i32; 3] = [1, 0, 0];
const M: [i32; 3] = [-1, 0, 0];

fn near(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() <= 2e-11 * expected.abs(),
        "{actual} != {expected}"
    );
}

fn carbon(hkls: &[[i32; 3]]) -> Vec<factors::Factor> {
    let cell = Cell {
        a: 2.,
        b: 2.,
        c: 2.,
        alpha: 90.,
        beta: 90.,
        gamma: 90.,
    };
    let atom = ExpandedAtom {
        element: "C",
        fractional: [0.; 3],
        occupancy: 1.,
        b_iso_a2: 0.,
    };
    factors::evaluate(cell, &[atom], hkls).unwrap()
}

fn lp(hkl: [i32; 3], lorentz_polarization: f64) -> SignedLp {
    SignedLp {
        hkl,
        lorentz_polarization,
    }
}

#[test]
fn signed_factors_use_explicit_lp_once_and_only_supplied_mates() {
    // IT92 neutral C, q²=1/4: (c + sum a_i exp(-b_i / 16))², 60-digit decimal.
    let f2 = 8.701_090_560_359_873;
    let factors = carbon(&[H, M]);
    let sticks = prepare_signed(&factors, &[lp(H, 2.), lp(M, 2.)]).unwrap();
    assert_eq!(sticks.len(), 2);
    near(sticks[0].area, 2. * f2);
    let at = |s: &[PreparedStick]| project(&[60.], G, s).unwrap()[0];
    let unit_height = (4. * LN_2 / PI).sqrt() / G.gaussian_fwhm_deg;
    near(at(&sticks[..1]), 2. * f2 * unit_height);
    near(at(&sticks), 4. * f2 * unit_height);
    // A caller which has already grouped a powder shell includes its multiplicity in area.
    near(at(&[PreparedStick { area: 4. * f2, ..S }]), at(&sticks));
}

#[test]
fn gaussian_at_bragg_center_and_half_max_on_nonuniform_grid() {
    // lambda/(2d)=1/2 -> 2theta=60°. No shift, bin-width multiplication or clipping.
    let y = project(&[58., 59.9, 60., 60.1, 60.2], G, &[S]).unwrap();
    let height = S.area * (4. * LN_2 / PI).sqrt() / G.gaussian_fwhm_deg;
    near(y[1], height / 2.);
    near(y[2], height);
    near(y[3], height / 2.);
    near(y[4], height / 16.);
}

#[test]
fn gaussian_and_mixed_voigt_area_are_not_renormalized_on_a_finite_window() {
    // Independent Gaussian-Cauchy CDF convolution for g=.2, l=.3, half-window 2°:
    // tests/fixtures/voigt-profile-reference.json, computed at 80 decimal digits.
    let grid: Vec<_> = (0..=4000).map(|i| 58. + i as f64 / 1000.).collect();
    for (l, expected) in [(0., 1.), (0.3, 0.952_257_139_865_015_7)] {
        let y = project(
            &grid,
            Geometry {
                lorentzian_fwhm_deg: l,
                ..G
            },
            &[S],
        )
        .unwrap();
        let area: f64 = y
            .windows(3)
            .step_by(2)
            .map(|p| p[0] + 4. * p[1] + p[2])
            .sum();
        near(area / 3000., S.area * expected);
    }
}

#[test]
fn overlap_and_out_of_window_tails_are_added_without_thresholds() {
    // lambda=2 gives 2theta=60° and 90°. Pure Lorentzian FWHM=2 -> 1/(pi * (1+x²)).
    let geometry = Geometry {
        gaussian_fwhm_deg: 0.,
        lorentzian_fwhm_deg: 2.,
        ..G
    };
    let sticks = [
        S,
        PreparedStick { q2: 0.5, area: 5. },
        PreparedStick { area: 4., ..S },
    ];
    let x = [60., 61., 63.];
    let y = project(&x, geometry, &sticks).unwrap();
    for (p, value) in x.into_iter().zip(y) {
        near(
            value,
            (7. / (1. + (p - 60.).powi(2)) + 5. / (1. + (p - 90.).powi(2))) / PI,
        );
    }
    let weak = PreparedStick { area: 1e-20, ..S };
    near(project(&[60.], geometry, &[weak]).unwrap()[0], 1e-20 / PI);
    assert_eq!(
        project(&x, geometry, &[PreparedStick { area: 0., ..S }]).unwrap(),
        vec![0.; 3]
    );
}

#[test]
fn malformed_signed_tables_and_unrepresentable_areas_fail_atomically() {
    let f = carbon(&[H, M]);
    assert_eq!(prepare_signed(&f, &[lp(H, 1.)]), Err(Refusal::Pairing));
    assert_eq!(
        prepare_signed(&f, &[lp(M, 1.), lp(H, 1.)]),
        Err(Refusal::Pairing)
    );
    assert_eq!(
        prepare_signed(&[f[0]; 2], &[lp(H, 1.); 2]),
        Err(Refusal::Duplicate(1))
    );
    for bad in [0., -1., f64::NAN, f64::INFINITY] {
        assert_eq!(
            prepare_signed(&f, &[lp(H, 1.), lp(M, bad)]),
            Err(Refusal::Correction(1))
        );
    }
    let mut broken = f.clone();
    broken[1].intensity = -1.;
    assert_eq!(
        prepare_signed(&broken, &[lp(H, 1.), lp(M, 1.)]),
        Err(Refusal::Factor(1))
    );
    assert_eq!(
        prepare_signed(&f, &[lp(H, 1.), lp(M, f64::MAX)]),
        Err(Refusal::Numeric)
    );
    assert_eq!(
        project(
            &[60.],
            G,
            &[PreparedStick {
                area: f64::MAX,
                ..S
            }]
        ),
        Err(Refusal::Numeric)
    );
}

#[test]
fn invalid_axes_kernels_and_bragg_domain_are_not_silently_truncated() {
    for x in [
        vec![0., 0.],
        vec![2., 1.],
        vec![0., f64::NAN],
        vec![1., 180.],
    ] {
        assert_eq!(project(&x, G, &[S]), Err(Refusal::Grid(1)));
    }
    assert_eq!(project(&[-1.], G, &[S]), Err(Refusal::Grid(0)));
    for bad in [
        Geometry {
            wavelength_a: 0.,
            ..G
        },
        Geometry {
            wavelength_a: f64::NAN,
            ..G
        },
        Geometry {
            gaussian_fwhm_deg: 0.,
            ..G
        },
        Geometry {
            lorentzian_fwhm_deg: -1.,
            ..G
        },
        Geometry {
            gaussian_fwhm_deg: f64::INFINITY,
            ..G
        },
    ] {
        assert_eq!(project(&[60.], bad, &[S]), Err(Refusal::Geometry));
    }
    for bad in [
        PreparedStick { area: -1., ..S },
        PreparedStick {
            area: f64::NAN,
            ..S
        },
        PreparedStick { q2: 0., ..S },
        PreparedStick {
            q2: f64::INFINITY,
            ..S
        },
    ] {
        assert_eq!(project(&[60.], G, &[S, bad]), Err(Refusal::Stick(1)));
    }
    for q2 in [1., 1.1] {
        assert_eq!(
            project(&[60.], G, &[S, PreparedStick { q2, ..S }]),
            Err(Refusal::Bragg(1))
        );
    }
}

#[test]
fn dimensions_and_total_work_are_bounded_before_allocating_shape_data() {
    assert_eq!(project(&[], G, &[S]), Err(Refusal::Limit));
    assert_eq!(project(&[60.], G, &[]), Err(Refusal::Limit));
    assert_eq!(project(&[60.], G, &vec![S; 65_537]), Err(Refusal::Limit));
    assert_eq!(
        project(&vec![0.; crate::MAX_POINTS + 1], G, &[S]),
        Err(Refusal::Limit)
    );
    assert_eq!(
        project(&vec![0.; 4001], G, &vec![S; 2000]),
        Err(Refusal::Limit)
    );
}

#[test]
fn preflight_accepts_exact_limits_and_rejects_bad_requests_before_factor_evaluation() {
    let grid: Vec<_> = (0..crate::MAX_POINTS).map(|i| i as f64 / 2000.).collect();
    assert_eq!(preflight(&grid, G, 40), Ok(()));
    assert_eq!(preflight(&grid, G, 41), Err(Refusal::Limit));
    assert_eq!(preflight(&[0.], G, 65_536), Ok(()));
    assert_eq!(preflight(&[0.], G, 65_537), Err(Refusal::Limit));
    assert_eq!(preflight(&[0.], G, usize::MAX), Err(Refusal::Limit));
    assert_eq!(preflight(&[0., 0.], G, 1), Err(Refusal::Grid(1)));
    assert_eq!(
        preflight(
            &[0.],
            Geometry {
                wavelength_a: 5.01,
                ..G
            },
            1
        ),
        Err(Refusal::Geometry)
    );
    assert_eq!(
        preflight(
            &[0.],
            Geometry {
                gaussian_fwhm_deg: 1e-320,
                ..G
            },
            1
        ),
        Err(Refusal::Geometry)
    );
}

//! Independent analytic references, evaluated to 60 decimal digits from the
//! printed IT92 coefficients for C and O. No profile, scale or Friedel factor.
use super::*;

const CELL: Cell = Cell {
    a: 5.,
    b: 5.,
    c: 5.,
    alpha: 90.,
    beta: 90.,
    gamma: 90.,
};
const C: ExpandedAtom<'static> = ExpandedAtom {
    element: "C",
    fractional: [0.; 3],
    occupancy: 1.,
    b_iso_a2: 0.,
};
const H: [i32; 3] = [1, 0, 0];

fn near(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() <= 2e-12 * expected.abs(),
        "{actual} != {expected}"
    );
}

#[test]
fn signed_order_duplicates_and_mixed_site_interference() {
    // At h00, F = A + i^h B where A is the weighted C/O amplitude,
    // B the quarter-translated O amplitude, each including exp(-Biso h²/256).
    let atoms = [
        ExpandedAtom {
            occupancy: 0.375,
            b_iso_a2: 1.5,
            ..C
        },
        ExpandedAtom {
            element: "O",
            occupancy: 0.625,
            b_iso_a2: 0.5,
            ..C
        },
        ExpandedAtom {
            element: "O",
            fractional: [0.25, 0., 0.],
            occupancy: 0.25,
            b_iso_a2: 2.,
        },
    ];
    let hkls = [[2, 0, 0], H, [-1, 0, 0], [4, 0, 0], H];
    let f = evaluate(Cell { a: 8., ..CELL }, &atoms, &hkls).unwrap();
    assert_eq!(f.iter().map(|r| r.hkl).collect::<Vec<_>>(), hkls);
    near(f[0].real, 4.324981280215901);
    near(f[1].real, 6.89000210867292);
    near(f[1].imag, 1.9071464661982005);
    near(f[1].intensity, 51.10933670104957);
    near(f[2].real, f[1].real);
    near(f[2].imag, -f[1].imag);
    near(f[3].real, 4.980341663876185);
    assert_eq!(f[1], f[4]);
}

#[test]
fn cell_coordinates_occupancy_and_displacement_are_live_inputs() {
    // q²=6/a² in a cubic cell. Phase turns progress 1/4 -> 1/8 -> 3/8 -> 1/4.
    let one = |a, atom| {
        evaluate(
            Cell {
                a,
                b: a,
                c: a,
                ..CELL
            },
            &[atom],
            &[[1, 2, -1]],
        )
        .unwrap()[0]
    };
    let mut o = ExpandedAtom {
        element: "O",
        fractional: [0.125; 3],
        occupancy: 0.25,
        b_iso_a2: 0.5,
    };
    near(one(4., o).imag, 0.9562403872228697);
    near(one(8., o).imag, 1.5863904048170383);
    o.fractional[0] = 0.;
    near(one(8., o).real, 1.1217474128554001);
    o.fractional[1] = 0.25;
    near(one(8., o).real, -1.1217474128554001);
    o.fractional[2] = 0.25;
    o.occupancy = 0.625;
    near(one(8., o).imag, 1.5863904048170383 * 2.5);
    o.b_iso_a2 = 1.5;
    near(one(8., o).imag, 3.8741042766749767);
}

#[test]
fn monoclinic_metric_keeps_the_sign_of_the_cross_term() {
    // 1/d² = (1/36 + l²/64 + l/48) / (3/4) for 10l.
    let cell = Cell {
        a: 6.,
        b: 7.,
        c: 8.,
        beta: 120.,
        ..CELL
    };
    let f = evaluate(cell, &[C], &[[1, 0, -2], [1, 0, 2]]).unwrap();
    near(f[0].q2, 7. / 108.);
    near(f[0].real, 4.676603965812035);
    near(f[1].q2, 19. / 108.);
    near(f[1].real, 3.4288215001403874);
}

#[test]
fn retained_cancellation_and_weak_factors_below_legacy_cutoffs() {
    let second = ExpandedAtom {
        fractional: [0.5; 3],
        ..C
    };
    let equal = evaluate(CELL, &[C, second], &[H]).unwrap();
    assert_eq!(equal[0].intensity, 0.);
    let weak = ExpandedAtom {
        occupancy: 0.999,
        ..second
    };
    let f = evaluate(CELL, &[C, weak], &[[1, 1, 0], H]).unwrap();
    near(f[1].intensity, 2.608802957834168e-5);
    assert!(f[1].intensity < f[0].intensity * 1e-6);
    // F = f_C + 1e-20 f_C - f_C. Plain summation loses this residual.
    let trace = ExpandedAtom {
        fractional: [0., 0.25, 0.],
        occupancy: 1e-20,
        ..C
    };
    for atoms in [[C, trace, second], [C, second, trace]] {
        let q = evaluate(CELL, &atoms, &[H]).unwrap()[0];
        near(q.real, 5.107644229812966e-20);
        near(q.intensity, 2.608802957834168e-39);
    }
    let low = evaluate(Cell { a: 200., ..CELL }, &[C], &[H]).unwrap()[0];
    near(low.q2, 0.000025);
    near(low.real, 5.9985491433511875);
}

#[test]
fn sub_ulp_departure_from_a_half_turn_is_not_snapped_to_an_absence() {
    // At 110, F = f_C(1 - exp(2πi δ)). Rounding (1/2 + δ) to f64 first
    // would erase this displacement. The O(δ²) amplitude is below tolerance.
    let shifted = ExpandedAtom {
        fractional: [0.5, 2.0_f64.powi(-60), 0.],
        ..C
    };
    let f = evaluate(CELL, &[C, shifted], &[[1, 1, 0]]).unwrap()[0];
    near(f.imag, -2.424222891581598e-17);
    near(f.intensity, 5.876856628068244e-34);
}

#[test]
fn invalid_sites_and_overfilled_exact_mixtures_are_rejected() {
    use Refusal::*;
    for (atom, why) in [
        (ExpandedAtom { element: "Xx", ..C }, Element(0)),
        (
            ExpandedAtom {
                fractional: [1., 0., 0.],
                ..C
            },
            Position(0),
        ),
        (
            ExpandedAtom {
                fractional: [0., f64::NAN, 0.],
                ..C
            },
            Position(0),
        ),
        (
            ExpandedAtom {
                fractional: [0., 0., -0.1],
                ..C
            },
            Position(0),
        ),
        (
            ExpandedAtom {
                occupancy: 1.1,
                ..C
            },
            Occupancy(0),
        ),
        (
            ExpandedAtom {
                occupancy: f64::NAN,
                ..C
            },
            Occupancy(0),
        ),
        (
            ExpandedAtom {
                occupancy: -0.1,
                ..C
            },
            Occupancy(0),
        ),
        (
            ExpandedAtom {
                b_iso_a2: -0.1,
                ..C
            },
            Displacement(0),
        ),
        (
            ExpandedAtom {
                b_iso_a2: f64::INFINITY,
                ..C
            },
            Displacement(0),
        ),
        (ExpandedAtom { occupancy: 0., ..C }, NoScatterers),
    ] {
        assert_eq!(evaluate(CELL, &[atom], &[H]), Err(why));
    }
    let over = ExpandedAtom {
        element: "O",
        fractional: [-0., 0., 0.],
        occupancy: 0.1,
        ..C
    };
    assert_eq!(evaluate(CELL, &[C, over], &[H]), Err(Occupancy(1)));
}

#[test]
fn invalid_metric_indices_extrapolation_and_underflow_fail_the_whole_batch() {
    for cell in [
        Cell { a: -1., ..CELL },
        Cell {
            alpha: f64::NAN,
            ..CELL
        },
        Cell {
            gamma: 270.,
            ..CELL
        },
        Cell {
            alpha: 10.,
            beta: 10.,
            gamma: 120.,
            ..CELL
        },
        Cell {
            gamma: 0.00001,
            ..CELL
        },
    ] {
        assert_eq!(evaluate(cell, &[C], &[H]), Err(Refusal::Cell));
    }
    for h in [[0; 3], [i32::MIN, 0, 0], [0, MAX_INDEX as i32 + 1, 0]] {
        assert_eq!(evaluate(CELL, &[C], &[H, h]), Err(Refusal::Index(1)));
    }
    assert_eq!(
        evaluate(CELL, &[C], &[H, [21, 0, 0]]),
        Err(Refusal::Range(1))
    );
    let too_large = ExpandedAtom {
        b_iso_a2: 1e10,
        ..C
    };
    assert_eq!(evaluate(CELL, &[too_large], &[H]), Err(Refusal::Numeric(0)));
    let too_small = ExpandedAtom {
        occupancy: 1e-200,
        ..C
    };
    assert_eq!(evaluate(CELL, &[too_small], &[H]), Err(Refusal::Numeric(0)));
}

#[test]
fn preflight_caps_each_dimension_and_the_cartesian_product() {
    let bad = ExpandedAtom { element: "?", ..C };
    for (n, m) in [
        (0, 1),
        (1, 0),
        (MAX_ATOMS + 1, 1),
        (1, MAX_HKLS + 1),
        (MAX_ATOMS, MAX_TERMS / MAX_ATOMS + 1),
    ] {
        assert_eq!(
            evaluate(CELL, &vec![bad; n], &vec![H; m]),
            Err(Refusal::Limit)
        );
    }
}

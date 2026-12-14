use apio_xrd::{
    archive_replay::{
        MAX_LINE_TERMS, MAX_ROWS, METHOD, Request, StoredReflection, replay_stored_v1,
    },
    split_pseudo_voigt::SplitPseudoVoigt,
};

const ROW: StoredReflection = StoredReflection {
    location_deg: 19.3,
    d_a: 4.57,
    fwhm_deg: 0.31,
    asymmetry: 1.42,
    eta_low: -0.45,
    eta_high: 1.32,
    intensity_obs: 54.,
};
const ROWS: [StoredReflection; 4] = [
    ROW,
    StoredReflection {
        location_deg: 24.021,
        d_a: 3.8,
        fwhm_deg: 0.72,
        asymmetry: 0.82,
        eta_low: 0.22,
        eta_high: -0.38,
        intensity_obs: 31.5,
    },
    StoredReflection {
        location_deg: 40.1,
        d_a: 2.24,
        fwhm_deg: 0.8,
        asymmetry: 1.1,
        eta_low: 0.4,
        eta_high: 0.6,
        intensity_obs: 0.,
    },
    StoredReflection {
        location_deg: 81.3,
        d_a: 1.18,
        fwhm_deg: 2.4,
        asymmetry: 0.51,
        eta_low: 1.54,
        eta_high: 0.48,
        intensity_obs: 10.,
    },
];

fn fixture<'a>() -> Request<'a> {
    Request {
        x_deg: &[
            8., 18.55, 19.01, 19.2, 19.3, 19.45, 22.17, 23.99, 24.5, 35., 55., 78.,
        ],
        sigma: &[
            0.41, 0.63, 2.2, 2., 4., 0.54, 0.44, 1.1, 0.47, 0.02, 0.1, 1.5,
        ],
        target: &[
            -0.02, 0.13, 1.2, 85., 125., 20.5, 1.1, 32., 6.5, 0.04, 0.05, -0.01,
        ],
        lambda1_a: 1.5406,
        lambda2_a: 1.54439,
        ka2_over_ka1: 0.497,
        t0_deg: -0.0417,
        rows: &ROWS,
    }
}
fn close(y: f64, reference: f64) {
    assert!(
        (y - reference).abs() <= 3e-12 * reference.abs().max(1e-2),
        "{y:e} vs {reference:e}"
    );
}

#[test]
fn signed_replay_includes_zero_and_outside_rows_without_clipping() {
    // Independent 75-digit evaluation of both branches on a generated irregular grid.
    let r = replay_stored_v1(fixture()).unwrap();
    assert_eq!(METHOD, "archived-signed-eq17-obs-doublet-t0-v1");
    assert_eq!(r.method, METHOD);
    assert_eq!(
        r.request_sha256,
        "d0d820fa0b3130dbb445194094f7e60babae52ea41504aa6478c27f6dd51583f"
    );
    assert_eq!((r.points, r.rows), (12, 4));
    assert_eq!((r.zero_area_rows, r.outside_grid_rows), (1, 1));
    assert_eq!((r.negative_eta_rows, r.out_of_domain_eta_rows), (2, 3));
    assert_eq!((r.negative_points, r.negative_line_terms), (2, 10));
    let expected = [
        -0.005745311060634643,
        -2.0761925943533157,
        28.306992281540012,
        118.55410710214326,
        123.11891487911572,
        52.38633884162158,
        0.6117721596903651,
        42.097580775281585,
        13.506355732904849,
        0.002935429047053444,
        0.0063627390147254935,
        0.3118230169015403,
    ];
    assert_eq!(r.projected.len(), expected.len());
    for (&y, v) in r.projected.iter().zip(expected) {
        close(y, v)
    }
    close(r.weighted_rel_pct, 89.71808138535016);
    close(r.max_abs_error, 33.55410710214326);
    assert_eq!(r.max_point_index, 3);
    assert_eq!(replay_stored_v1(fixture()).unwrap().projected, r.projected);
    assert!(SplitPseudoVoigt::new(ROW.fwhm_deg, ROW.asymmetry, ROW.eta_low, ROW.eta_high).is_err());
}

#[test]
fn on_the_physical_subset_the_offset_is_applied_once_to_both_lines() {
    let row = StoredReflection {
        eta_low: 0.24,
        eta_high: 0.95,
        ..ROW
    };
    let rows = [row];
    let input = Request {
        rows: &rows,
        t0_deg: 0.15,
        ..fixture()
    };
    let got = replay_stored_v1(input).unwrap();
    let kernel =
        SplitPseudoVoigt::new(row.fwhm_deg, row.asymmetry, row.eta_low, row.eta_high).unwrap();
    let bragg = |lambda: f64| 2. * (lambda / (2. * row.d_a)).asin().to_degrees();
    let center = row.location_deg + input.t0_deg;
    let secondary = center + (bragg(input.lambda2_a) - bragg(input.lambda1_a));
    let q = input.ka2_over_ka1;
    for (x, y) in input.x_deg.iter().zip(got.projected) {
        let ref_y = row.intensity_obs / (1. + q)
            * (kernel.density(x - center).unwrap() + q * kernel.density(x - secondary).unwrap());
        close(y, ref_y);
    }
    assert_eq!((got.negative_points, got.out_of_domain_eta_rows), (0, 0));
}

#[test]
fn identity_covers_original_order_controls_and_unmodified_grid_bytes() {
    let input = fixture();
    let base = replay_stored_v1(input).unwrap();
    let mut reversed = ROWS;
    reversed.reverse();
    let mut revised = ROWS;
    revised[2].intensity_obs = -0.;
    let mut x = input.x_deg.to_vec();
    x[1] = x[1].next_up();
    let mut sig = input.sigma.to_vec();
    sig[6] = sig[6].next_up();
    for q in [
        Request {
            rows: &reversed,
            ..input
        },
        Request {
            rows: &revised,
            ..input
        },
        Request { x_deg: &x, ..input },
        Request {
            sigma: &sig,
            ..input
        },
        Request {
            lambda1_a: input.lambda1_a.next_down(),
            ..input
        },
        Request {
            lambda2_a: input.lambda2_a.next_up(),
            ..input
        },
        Request {
            ka2_over_ka1: 0.5,
            ..input
        },
        Request {
            t0_deg: 0.,
            ..input
        },
    ] {
        assert_ne!(
            replay_stored_v1(q).unwrap().request_sha256,
            base.request_sha256
        );
    }
    let perfect = replay_stored_v1(Request {
        target: &base.projected,
        ..input
    })
    .unwrap();
    assert_ne!(perfect.request_sha256, base.request_sha256);
    assert_eq!(perfect.projected, base.projected);
    assert_eq!(
        (
            perfect.weighted_rel_pct,
            perfect.max_abs_error,
            perfect.max_point_index
        ),
        (0., 0., 0)
    );
}

#[test]
fn weights_are_absolute_sigmas_and_never_part_of_projection() {
    let r = fixture();
    let base = replay_stored_v1(r).unwrap();
    let sigma = r.sigma.iter().map(|s| s * 1e160).collect::<Vec<_>>();
    let scaled = replay_stored_v1(Request { sigma: &sigma, ..r }).unwrap();
    close(base.weighted_rel_pct, scaled.weighted_rel_pct);
    assert_eq!(base.projected, scaled.projected);
    let uniform = replay_stored_v1(Request {
        sigma: &[1.; 12],
        ..r
    })
    .unwrap();
    assert_ne!(uniform.weighted_rel_pct, base.weighted_rel_pct);
    assert_eq!(uniform.projected, base.projected);
    let rows = [StoredReflection {
        intensity_obs: 0.,
        ..ROW
    }];
    let zero = replay_stored_v1(Request { rows: &rows, ..r }).unwrap();
    assert_eq!(zero.projected, vec![0.; 12]);
    assert_eq!(zero.weighted_rel_pct, 100.);
}

#[test]
fn rejects_broken_shapes_even_when_an_observed_area_is_zero() {
    for row in [
        StoredReflection {
            location_deg: f64::NAN,
            ..ROW
        },
        StoredReflection {
            location_deg: 180.,
            ..ROW
        },
        StoredReflection { d_a: 0.77, ..ROW },
        StoredReflection {
            d_a: f64::INFINITY,
            ..ROW
        },
        StoredReflection {
            fwhm_deg: 0.,
            ..ROW
        },
        StoredReflection {
            asymmetry: 0.,
            ..ROW
        },
        StoredReflection {
            eta_low: 3.2,
            ..ROW
        },
        StoredReflection {
            eta_high: f64::INFINITY,
            ..ROW
        },
        StoredReflection {
            eta_low: -f64::MAX,
            ..ROW
        },
        StoredReflection {
            eta_high: 4.,
            ..ROW
        },
    ] {
        let rows = [
            ROW,
            StoredReflection {
                intensity_obs: 0.,
                ..row
            },
        ];
        assert!(
            replay_stored_v1(Request {
                rows: &rows,
                ..fixture()
            })
            .is_err()
        );
    }
    for area in [-0.01, f64::NAN, f64::INFINITY, f64::MAX] {
        let rows = [StoredReflection {
            intensity_obs: area,
            ..ROW
        }];
        assert!(
            replay_stored_v1(Request {
                rows: &rows,
                ..fixture()
            })
            .is_err()
        );
    }
}

#[test]
fn rejects_unscorable_grids_or_unsupported_doublets() {
    let q = fixture();
    let mut backwards = q.x_deg.to_vec();
    backwards.reverse();
    let mut broken = q.target.to_vec();
    broken[3] = f64::NAN;
    for bad in [
        Request { rows: &[], ..q },
        Request { x_deg: &[], ..q },
        Request {
            x_deg: &backwards,
            ..q
        },
        Request {
            x_deg: &[1.; 12],
            ..q
        },
        Request {
            x_deg: &[f64::NAN; 12],
            ..q
        },
        Request {
            sigma: &[1.; 11],
            ..q
        },
        Request {
            sigma: &[0.; 12],
            ..q
        },
        Request {
            sigma: &[-1.; 12],
            ..q
        },
        Request {
            sigma: &[f64::INFINITY; 12],
            ..q
        },
        Request {
            target: &[1.; 13],
            ..q
        },
        Request {
            target: &[0.; 12],
            ..q
        },
        Request {
            target: &broken,
            ..q
        },
        Request { lambda1_a: 0., ..q },
        Request {
            lambda2_a: q.lambda1_a,
            ..q
        },
        Request {
            lambda2_a: f64::NAN,
            ..q
        },
        Request {
            ka2_over_ka1: 0.,
            ..q
        },
        Request {
            ka2_over_ka1: f64::INFINITY,
            ..q
        },
        Request {
            t0_deg: f64::NAN,
            ..q
        },
        Request { t0_deg: -20., ..q },
    ] {
        assert!(replay_stored_v1(bad).is_err());
    }
}

#[test]
fn finite_scaled_gaussian_tails_survive_underflow_of_the_unit_peak() {
    let rows = [StoredReflection {
        fwhm_deg: 0.1,
        asymmetry: 1.,
        intensity_obs: 1e300,
        eta_low: 0.,
        eta_high: 0.,
        ..ROW
    }];
    let result = replay_stored_v1(Request {
        rows: &rows,
        x_deg: &[21.1, 21.13],
        sigma: &[1., 1.],
        target: &[1e-80, 1e-90],
        ..fixture()
    })
    .unwrap();
    for (got, reference) in result
        .projected
        .iter()
        .zip([1.496852181270831e-87, 1.2862680638899287e-100])
    {
        assert!((got / reference - 1.).abs() < 1e-11);
    }
}

#[test]
fn an_overflowing_scaled_distance_must_not_look_like_a_zero_projection() {
    // Both sides retain nonzero Lorentz tails. A naive (offset / half)^2
    // becomes infinity and erases every line despite the large stored area.
    let rows = [StoredReflection {
        fwhm_deg: 1e-200,
        intensity_obs: 1e250,
        eta_low: 1.,
        eta_high: 1.,
        ..ROW
    }];
    let invalid = Request {
        rows: &rows,
        ..fixture()
    };
    assert!(replay_stored_v1(invalid).is_err());
}

#[test]
fn work_budget_counts_both_lines_even_for_zero_and_outside_rows() {
    let zero = StoredReflection {
        location_deg: 121.,
        intensity_obs: 0.,
        ..ROW
    };
    let rows = vec![zero; MAX_ROWS + 1];
    let q = Request {
        rows: &rows,
        ..fixture()
    };
    let limit = |bad| {
        assert_eq!(
            replay_stored_v1(bad).unwrap_err().to_string(),
            "XRD_ARCHIVE_REPLAY_LIMIT"
        )
    };
    limit(q);
    let x = vec![0.; apio_xrd::MAX_POINTS + 1];
    limit(Request {
        x_deg: &x,
        ..fixture()
    });
    let n = 5275;
    let x = vec![0.; n];
    let sigma = vec![1.; n];
    let count = MAX_LINE_TERMS / (n * 2) + 1;
    assert!(count < MAX_ROWS);
    limit(Request {
        x_deg: &x,
        target: &sigma,
        sigma: &sigma,
        rows: &rows[..count],
        ..fixture()
    });
}

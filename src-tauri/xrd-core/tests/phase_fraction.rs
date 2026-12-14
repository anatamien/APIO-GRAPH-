//! Known weight mixture under both scale conventions, no measured data.
use apio_xrd::phase_fraction::{
    PhaseColumn, ScaleConvention, SyntheticMixture, fit_synthetic_mixture_v1,
};

const MASS: [f64; 3] = [135., 85., 125.];
const VOL: [f64; 3] = [19., 14., 52.];
const WT: [f64; 3] = [31.37, 34.42, 34.21];
const PROFILE: [[f64; 9]; 3] = [
    [101., 28., 9., 0., 0., 0., 0., 0., 0.],
    [0., 0., 0., 105., 21., 14., 0., 0., 0.],
    [0., 0., 0., 0., 0., 0., 80., 16., 40.],
];

fn mixture(
    order: [usize; 3],
    normalization: ScaleConvention,
    conversion: ScaleConvention,
    magnitude: f64,
    case: &str,
) -> anyhow::Result<apio_xrd::phase_fraction::SyntheticFractionFit> {
    let background = [12.; 9];
    let held = [false, true, false, false, true, false, false, true, false];
    let sigma = [0.5, 2., 1., 5., 1., 0.5, 2., 1., 10.];
    let mut y = background;
    let mut shapes = PROFILE;
    for (i, p) in PROFILE.iter().enumerate() {
        let scale = magnitude * WT[i] / (MASS[i] * VOL[i]);
        for (row, v) in p.iter().enumerate() {
            if case != "boundary" || i != 2 {
                y[row] += v * scale;
            }
        }
        if normalization == ScaleConvention::CellMassSquaredNormalized {
            for z in &mut shapes[i] {
                *z /= MASS[i].powi(2);
            }
        }
    }
    if case == "held-signal" {
        y[4] += 14.;
    }
    if case == "rank" {
        shapes[2] = shapes[1];
    }
    if case == "nearly-collinear" {
        shapes[2] = shapes[1];
        shapes[2][8] = 4e-9;
    }
    if case == "negative" {
        shapes[2][1] = -1.;
    }
    if case == "only-held" {
        shapes[2] = [0.; 9];
        shapes[2][7] = 4.;
    }
    let columns = order.map(|i| PhaseColumn {
        values: &shapes[i],
        cell_mass_u: MASS[i],
        cell_volume_a3: if case == "bad-volume" && i == 2 {
            0.
        } else {
            VOL[i]
        },
    });
    fit_synthetic_mixture_v1(SyntheticMixture {
        convention: conversion,
        phases: &columns,
        intensity: &y,
        fixed_background: &background,
        sigma: &sigma,
        held_out: &held,
    })
}

#[test]
fn both_structural_conventions_recover_named_ordered_weight_truth() -> anyhow::Result<()> {
    for mode in [
        ScaleConvention::RawStructureFactors,
        ScaleConvention::CellMassSquaredNormalized,
    ] {
        for order in [[0, 1, 2], [2, 0, 1], [1, 2, 0]] {
            let r = mixture(order, mode, mode, 1.53, "base")?;
            for (p, i) in order.into_iter().enumerate() {
                assert!((r.relative_weight_pct[p] - WT[i]).abs() < 1e-10);
                let normalized = 1.53 * WT[i] / (MASS[i] * VOL[i]);
                let truth_scale = if mode == ScaleConvention::RawStructureFactors {
                    normalized
                } else {
                    normalized * MASS[i].powi(2)
                };
                assert!((r.phase_scales[p] / truth_scale - 1.).abs() < 1e-11);
            }
            assert!(r.train_rms_sigma < 1e-10 && r.held_out_rms_sigma < 1e-10);
        }
    }
    Ok(())
}

#[test]
fn crossed_convention_is_not_silently_characterized_as_equivalent() -> anyhow::Result<()> {
    let r = mixture(
        [0, 1, 2],
        ScaleConvention::RawStructureFactors,
        ScaleConvention::CellMassSquaredNormalized,
        1.53,
        "base",
    )?;
    let max_error = r
        .relative_weight_pct
        .iter()
        .zip(WT)
        .map(|(a, b)| (a - b).abs())
        .fold(0., f64::max);
    assert!(r.train_rms_sigma < 1e-10 && max_error > 15.0);
    Ok(())
}

#[test]
fn held_out_rows_never_change_training_fit_and_common_scale_does_not_change_fractions()
-> anyhow::Result<()> {
    let mode = ScaleConvention::RawStructureFactors;
    let base = mixture([0, 1, 2], mode, mode, 1.53, "base")?;
    let h = mixture([0, 1, 2], mode, mode, 1.53, "held-signal")?;
    assert_eq!(h.phase_scales, base.phase_scales);
    assert_eq!(h.relative_weight_pct, base.relative_weight_pct);
    assert!((h.held_out_rms_sigma - 14. / 3_f64.sqrt()).abs() < 1e-10);
    let far = mixture([0, 1, 2], mode, mode, 1.53e100, "base")?;
    for (a, b) in far.relative_weight_pct.iter().zip(WT) {
        assert!((a - b).abs() < 2e-11);
    }
    Ok(())
}

#[test]
fn numerical_singularities_and_boundary_do_not_produce_fractions() {
    let mode = ScaleConvention::RawStructureFactors;
    for (case, expected) in [
        ("rank", "XRD_QPA_SYNTHETIC_RANK"),
        ("nearly-collinear", "XRD_QPA_SYNTHETIC_RANK"),
        ("only-held", "XRD_QPA_SYNTHETIC_RANK"),
        ("negative", "XRD_QPA_SYNTHETIC_INPUT"),
        ("bad-volume", "XRD_QPA_SYNTHETIC_INPUT"),
        ("boundary", "XRD_QPA_SYNTHETIC_BOUNDARY"),
    ] {
        let e = mixture([0, 1, 2], mode, mode, 1.53, case)
            .unwrap_err()
            .to_string();
        assert!(e.contains(expected), "{case}: {e}");
    }
}

/// Replay independent SciPy NNLS values, including all shared peak rows.
/// This also shows why the goodness of fit is not a weight-accuracy result.
#[test]
fn overlapping_noisy_control_matches_independent_nnls_not_the_planted_shares() -> anyhow::Result<()>
{
    let a = [
        [101., 28., 9., 8., 6., 1., 2., 0., 1.],
        [8., 3., 18., 105., 21., 14., 15., 3., 1.],
        [3., 1., 0., 12., 13., 8., 80., 16., 40.],
    ];
    let noise = [0.03, -0.20, 0.06, 0.10, -0.3, -0.17, 0.23, 0.09, -0.1];
    let bg = [12.; 9];
    let sigma = [0.5, 2., 1., 5., 1., 0.5, 2., 1., 10.];
    let h = [false, true, false, false, true, false, false, true, false];
    let y: Vec<_> = (0..9)
        .map(|i| {
            bg[i]
                + noise[i]
                + (0..3)
                    .map(|p| a[p][i] * 1.53 * WT[p] / (MASS[p] * VOL[p]))
                    .sum::<f64>()
        })
        .collect();
    let expected = [31.061562940194335, 28.698322234750055, 40.240114825055606];
    for convention in [
        ScaleConvention::RawStructureFactors,
        ScaleConvention::CellMassSquaredNormalized,
    ] {
        let mut c = a;
        if convention == ScaleConvention::CellMassSquaredNormalized {
            for j in 0..3 {
                for v in &mut c[j] {
                    *v /= MASS[j].powi(2);
                }
            }
        }
        let phases = [0, 1, 2].map(|j| PhaseColumn {
            values: &c[j],
            cell_mass_u: MASS[j],
            cell_volume_a3: VOL[j],
        });
        let f = fit_synthetic_mixture_v1(SyntheticMixture {
            convention,
            phases: &phases,
            intensity: &y,
            fixed_background: &bg,
            sigma: &sigma,
            held_out: &h,
        })?;
        for (u, v) in f.relative_weight_pct.iter().zip(expected) {
            assert!((u - v).abs() < 2e-11);
        }
        assert!((f.training_condition - 1.949196599629023).abs() < 1e-12);
        assert!((f.train_rms_sigma - 0.12532560289152814).abs() < 1e-12);
        assert!((f.held_out_rms_sigma - 0.14285174098574066).abs() < 1e-12);
    }
    Ok(())
}

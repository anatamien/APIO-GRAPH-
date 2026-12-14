use apio_xrd::decomposition::physical_pawley::{
    Group, Line, Request, fit_large_profile_v1, fit_v1,
};
use std::f64::consts::{LN_2, PI};

fn line(center_deg: f64, fraction: f64) -> Line {
    Line {
        center_deg,
        fwhm_deg: 0.061,
        asymmetry: 1.0,
        eta_low: 0.14,
        eta_high: 0.14,
        fraction,
    }
}
fn density(l: Line, x: f64) -> f64 {
    let a = 2.0 * (x - l.center_deg) / l.fwhm_deg;
    let g = 2.0 * (LN_2 / PI).sqrt() * (-LN_2 * a * a).exp() / l.fwhm_deg;
    let p = 2.0 / (PI * l.fwhm_deg * (1.0 + a * a));
    l.fraction * (l.eta_low * p + (1.0 - l.eta_low) * g)
}

#[test]
fn targets_full_grid_and_all_requested_groups_without_dense_diagnostic() {
    for g in [887, 959] {
        let n = 5275;
        let x = (0..n)
            .map(|i| 5.0 + 75.0 * i as f64 / (n - 1) as f64)
            .collect::<Vec<_>>();
        let bg = x.iter().map(|x| 7.0 + 0.013 * x).collect::<Vec<_>>();
        let sig = x.iter().map(|x| 1.2 + 0.01 * x).collect::<Vec<_>>();
        let held = (0..n).map(|i| i % 11 == 1).collect::<Vec<_>>();
        let groups = (0..g)
            .map(|i| {
                let c = 5.1 + 74.8 * i as f64 / (g - 1) as f64;
                Group {
                    id: format!("group-{i}"),
                    lines: vec![line(c, 0.68), line(c + 0.023, 0.32)],
                }
            })
            .collect::<Vec<_>>();
        let areas = (0..g)
            .map(|i| {
                if i == 0 || i == g - 1 || i % 43 == 19 {
                    0.25 + (i % 11) as f64 * 0.49
                } else {
                    0.0
                }
            })
            .collect::<Vec<_>>();
        let y = x
            .iter()
            .zip(&bg)
            .map(|(&x, &bg)| {
                bg + groups
                    .iter()
                    .zip(&areas)
                    .filter(|(_, a)| **a != 0.0)
                    .map(|(g, a)| a * g.lines.iter().map(|&l| density(l, x)).sum::<f64>())
                    .sum::<f64>()
            })
            .collect::<Vec<_>>();
        let q = Request {
            x_deg: &x,
            intensity: &y,
            sigma: &sig,
            fixed_background: &bg,
            held_out: &held,
            groups: &groups,
        };
        assert!(fit_v1(q).unwrap_err().to_string().contains("GROUP_LIMIT"));
        let fit = fit_large_profile_v1(q).unwrap();
        assert_eq!(fit.method, "large-fixed-physical-split-pv-pawley-v1");
        assert!(!fit.individual_areas_certified);
        assert_eq!(fit.groups.len(), g);
        assert_eq!(fit.fitted.len(), n);
        for (i, (got, want)) in fit.groups.iter().zip(areas).enumerate() {
            assert_eq!(got.id, groups[i].id);
            assert_eq!(
                got.centers_deg,
                groups[i]
                    .lines
                    .iter()
                    .map(|l| l.center_deg)
                    .collect::<Vec<_>>()
            );
            assert!((got.area - want).abs() < 2e-6, "{g}/{i}: {got:?}, {want}");
        }
        let max = fit
            .fitted
            .iter()
            .zip(&y)
            .map(|(a, b)| (a - b).abs())
            .fold(0., f64::max);
        assert!(max < 2e-5, "G={g}, max residual {max}");
        assert!(fit.held_out.as_ref().unwrap().rms_sigma < 1e-6);
        assert!(fit.relative_kkt <= 1e-8);
        println!(
            "G={g} all {n} points, max delta {max:.3e}, cert {:.3e}, active {}",
            fit.relative_kkt, fit.active_max
        );
    }
}

#[test]
fn identical_templates_are_retained_but_not_identified_and_held_observations_do_not_refit() {
    let x = (0..180).map(|i| 30. + i as f64 * 0.01).collect::<Vec<_>>();
    let l = line(30.8, 1.);
    let groups = ["a", "b"].map(|id| Group {
        id: id.into(),
        lines: vec![l],
    });
    let bg = vec![5.; x.len()];
    let sig = vec![1.; x.len()];
    let held = x.iter().map(|z| *z > 30.99).collect::<Vec<_>>();
    let y = x
        .iter()
        .map(|&v| 5. + 3. * density(l, v))
        .collect::<Vec<_>>();
    let build = |y| Request {
        x_deg: &x,
        intensity: y,
        sigma: &sig,
        fixed_background: &bg,
        held_out: &held,
        groups: &groups,
    };
    assert!(fit_v1(build(&y)).unwrap_err().to_string().contains("RANK"));
    let first = fit_large_profile_v1(build(&y)).unwrap();
    let mut changed = y.clone();
    changed[179] += 1.;
    let second = fit_large_profile_v1(build(&changed)).unwrap();
    assert_eq!(first.fitted, second.fitted);
    assert_eq!(second.groups.len(), 2);
    assert!(!second.individual_areas_certified);
    assert!((second.groups.iter().map(|a| a.area).sum::<f64>() - 3.).abs() < 1e-9);
    assert!(second.held_out.unwrap().rms_sigma > 1e-2);
}

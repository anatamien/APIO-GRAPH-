use apio_xrd::decomposition::physical_pawley::{Group, Line, Request, TrainingSupport, fit_v1};
use std::f64::consts::{LN_2, PI};

fn line(center_deg: f64, fraction: f64) -> Line {
    Line {
        center_deg,
        fwhm_deg: 0.39,
        asymmetry: 2.2,
        eta_low: 0.17,
        eta_high: 0.75,
        fraction,
    }
}

fn doublet(id: &str, center: f64) -> Group {
    Group {
        id: id.into(),
        lines: vec![
            line(center, 0.66),
            Line {
                fwhm_deg: 0.24,
                asymmetry: 0.55,
                eta_low: 0.7,
                eta_high: 0.4,
                ..line(center + 0.11, 0.34)
            },
        ],
    }
}

fn pure(id: &str, center: f64, eta: f64) -> Group {
    Group {
        id: id.into(),
        lines: vec![Line {
            eta_low: eta,
            eta_high: eta,
            asymmetry: 1.,
            ..line(center, 1.)
        }],
    }
}

// Direct, piecewise Eq. 17; independent of the product kernel and column builder.
fn literal(group: &Group, x: f64) -> f64 {
    group
        .lines
        .iter()
        .map(|line| {
            let d = x - line.center_deg;
            let (a, eta, opposite) = if d < 0. {
                (line.asymmetry, line.eta_low, line.eta_high)
            } else {
                (1. / line.asymmetry, line.eta_high, line.eta_low)
            };
            let norm = |e| e + (PI * LN_2).sqrt() * (1. - e);
            let k = (1. + a) * norm(opposite) / (norm(eta) + a * norm(opposite));
            let z = ((1. + a) * d / (a * line.fwhm_deg)).powi(2);
            let g = 2. * (LN_2 / PI).sqrt() * (-LN_2 * z).exp() / line.fwhm_deg;
            let l = 2. / (PI * line.fwhm_deg * (1. + z));
            line.fraction * k * (eta * l + (1. - eta) * g)
        })
        .sum()
}

struct Fixture {
    x: Vec<f64>,
    y: Vec<f64>,
    bg: Vec<f64>,
    sigma: Vec<f64>,
    held: Vec<bool>,
    groups: Vec<Group>,
}

impl Fixture {
    fn new(n: usize, groups: Vec<Group>) -> Self {
        let x: Vec<_> = (0..n)
            .map(|i| 20. + 16. * (i as f64 + 0.07 * (i as f64).sin()) / n as f64)
            .collect();
        Self {
            y: vec![14.; n],
            bg: x.iter().map(|x| 8. + 0.06 * x).collect(),
            sigma: x.iter().map(|x| 0.3 + x.sin().abs()).collect(),
            held: vec![false; n],
            x,
            groups,
        }
    }

    fn request(&self) -> Request<'_> {
        Request {
            x_deg: &self.x,
            intensity: &self.y,
            fixed_background: &self.bg,
            sigma: &self.sigma,
            held_out: &self.held,
            groups: &self.groups,
        }
    }

    fn rejected(&self, code: &str) {
        let error = fit_v1(self.request())
            .expect_err("expected refusal")
            .to_string();
        assert!(error.contains(code), "{error} should contain {code}");
    }
}

fn check(got: f64, expected: f64, tol: f64) {
    assert!((got - expected).abs() <= tol, "{got} vs {expected}");
}

#[test]
fn asymmetric_doublets_recover_overlapping_areas_and_include_a_remote_tail() {
    let groups = vec![
        doublet("a", 27.21),
        doublet("b", 27.24),
        pure("g", 30., 0.),
        pure("outside", 19.94, 1.),
    ];
    let areas = [16., 9., 7., 13.];
    let mut f = Fixture::new(801, groups);
    for (i, &x) in f.x.iter().enumerate() {
        f.y[i] = f.bg[i]
            + f.groups
                .iter()
                .zip(areas)
                .map(|(g, a)| literal(g, x) * a)
                .sum::<f64>();
        f.held[i] = i % 17 == 2 || (27.18..27.26).contains(&x);
    }
    let got = fit_v1(f.request()).unwrap();
    assert_eq!(got.method, "fixed-physical-split-pv-pawley-v1");
    assert_eq!(got.groups.len(), 4);
    for ((g, group), a) in got.groups.iter().zip(&f.groups).zip(areas) {
        assert_eq!(g.id, group.id);
        assert_eq!(
            g.centers_deg,
            group.lines.iter().map(|l| l.center_deg).collect::<Vec<_>>()
        );
        check(g.area, a, 1e-8);
    }
    assert_eq!(got.intensity_rank, 4);
    assert!((1. ..100.).contains(&got.intensity_condition));
    assert!(
        got.correlations
            .iter()
            .any(|c| c.first == "a" && c.second == "b" && c.value >= 0.95)
    );
    assert!(got.relative_kkt <= 1e-8);
    assert!(got.train.rms_sigma < 1e-9);
    assert!(got.held_out.as_ref().unwrap().rms_sigma < 1e-9);
    assert!(got.train.rwp_pct.unwrap() < 1e-9);
    assert!(got.projected[f.x.len() - 1] > 0.);
    for i in 0..f.x.len() {
        check(got.projected[i], f.y[i] - f.bg[i], 1e-9);
        check(got.fitted[i], f.y[i], 1e-9);
        assert_eq!(got.fitted[i], f.bg[i] + got.projected[i]);
        assert_eq!(got.residual[i], f.y[i] - got.fitted[i]);
    }
    let repeat = fit_v1(f.request()).unwrap();
    assert_eq!(got.request_sha256, repeat.request_sha256);
    assert_eq!(got.projected, repeat.projected);
}

#[test]
fn absolute_sigma_drives_nnls_and_held_observations_never_refit_the_peak() {
    let mut f = Fixture::new(501, vec![doublet("pair", 25.13)]);
    let (mut cy, mut cc) = (0., 0.);
    for (i, &x) in f.x.iter().enumerate() {
        let c = literal(&f.groups[0], x);
        f.held[i] = i % 9 == 0;
        f.y[i] = f.bg[i] + 3.2 * c + (i as f64 * 0.61).cos() * f.sigma[i];
        if !f.held[i] {
            cy += c * (f.y[i] - f.bg[i]) / f.sigma[i].powi(2);
            cc += (c / f.sigma[i]).powi(2);
        }
    }
    let got = fit_v1(f.request()).unwrap();
    check(got.groups[0].area, cy / cc, 2e-12);
    for (hold, score) in [(false, &got.train), (true, got.held_out.as_ref().unwrap())] {
        let indices: Vec<_> = (0..f.x.len()).filter(|&i| f.held[i] == hold).collect();
        assert_eq!(score.points, indices.len());
        let rss: f64 = indices
            .iter()
            .map(|&i| (got.residual[i] / f.sigma[i]).powi(2))
            .sum();
        let yy: f64 = indices.iter().map(|&i| (f.y[i] / f.sigma[i]).powi(2)).sum();
        check(score.rms_sigma, (rss / indices.len() as f64).sqrt(), 1e-12);
        check(score.rwp_pct.unwrap(), 100. * (rss / yy).sqrt(), 1e-12);
    }
    for i in (0..f.x.len()).step_by(9) {
        f.y[i] += 500.;
        f.bg[i] *= 0.999;
    }
    let contaminated = fit_v1(f.request()).unwrap();
    assert_eq!(
        got.groups[0].training_support,
        contaminated.groups[0].training_support
    );
    for i in (0..f.x.len()).step_by(9) {
        f.sigma[i] = 0.001;
    }
    let altered = fit_v1(f.request()).unwrap();
    let before = ratio(got.groups[0].training_support);
    let after = ratio(altered.groups[0].training_support);
    assert!(after < before / 10.);
    check(after, reference_support(&f, &f.groups[0]), 1e-14);
    assert_ne!(got.request_sha256, altered.request_sha256);
    assert_eq!(got.train.rms_sigma, altered.train.rms_sigma);
    assert_eq!(got.groups[0].area, altered.groups[0].area);
    assert_eq!(got.relative_kkt, altered.relative_kkt);
    assert_eq!(got.solves, altered.solves);
    assert_eq!(got.projected, altered.projected);
    assert!(altered.held_out.unwrap().rms_sigma > 1e5);
}

#[test]
fn a_fixed_background_above_counts_is_not_clipped_and_zero_held_norm_is_not_rwp_zero() {
    let mut f = Fixture::new(99, vec![pure("one", 25., 1.)]);
    f.y.fill(5.);
    let got = fit_v1(f.request()).unwrap();
    assert_eq!(got.groups[0].area, 0.);
    assert_eq!(got.fitted, f.bg);
    assert!(got.residual.iter().all(|v| *v < 0.));
    assert!(got.held_out.is_none());
    assert_eq!(got.groups[0].training_support, TrainingSupport::Ratio(1.));
    f.y[8] = 0.;
    f.held[8] = true;
    let held = fit_v1(f.request()).unwrap().held_out.unwrap();
    assert_eq!(held.rwp_pct, None);
    assert!(held.rms_sigma > 0.);
}

#[test]
fn unidentified_or_inseparable_groups_are_not_reported_as_separate_areas() {
    let mut f = Fixture::new(233, vec![doublet("a", 26.), doublet("b", 26.)]);
    f.rejected("RANK");
    f.groups[1] = doublet("b", 26.000_000_01);
    f.rejected("CONDITION");
    f.groups[1] = pure("no-support", 41., 0.);
    f.rejected("SUPPORT");
    f.groups[1] = pure("fully-held", 31., 0.);
    for (held, &x) in f.held.iter_mut().zip(&f.x) {
        *held = x > 23.4;
    }
    f.rejected("SUPPORT");
}

#[test]
fn no_implicit_spectrum_reweighting_shape_repair_or_archive_eta_extrapolation() {
    let mut f = Fixture::new(63, vec![pure("edge", 24., 0.)]);
    let valid = f.groups[0].lines[0];
    for (line, code) in [
        (
            Line {
                eta_low: -f64::EPSILON,
                ..valid
            },
            "ETA",
        ),
        (
            Line {
                eta_high: 1f64.next_up(),
                ..valid
            },
            "ETA",
        ),
        (
            Line {
                eta_low: f64::NAN,
                ..valid
            },
            "ETA",
        ),
        (
            Line {
                center_deg: 0.,
                ..valid
            },
            "LINE",
        ),
        (
            Line {
                center_deg: 180.,
                ..valid
            },
            "LINE",
        ),
        (
            Line {
                center_deg: f64::INFINITY,
                ..valid
            },
            "LINE",
        ),
        (
            Line {
                fwhm_deg: 0.044,
                ..valid
            },
            "LINE",
        ),
        (
            Line {
                fwhm_deg: 7.01,
                ..valid
            },
            "LINE",
        ),
        (
            Line {
                asymmetry: 0.2,
                ..valid
            },
            "LINE",
        ),
        (
            Line {
                asymmetry: 4.01,
                ..valid
            },
            "LINE",
        ),
        (
            Line {
                fraction: 1.02,
                ..valid
            },
            "LINE",
        ),
        (
            Line {
                fraction: 0.,
                ..valid
            },
            "LINE",
        ),
    ] {
        f.groups[0].lines[0] = line;
        f.rejected(code);
    }
    f.groups[0].lines = vec![line(28., 0.4), line(28., 0.6)];
    f.rejected("LINE");
    f.groups[0].lines = vec![];
    f.rejected("LINE");
    f.groups[0].lines = (0..6).map(|i| line(29. + i as f64, 1. / 6.)).collect();
    f.rejected("LINE");
    f.groups[0].lines = (0..5).map(|i| line(29. + i as f64, 0.2)).collect();
    let got = fit_v1(f.request()).unwrap();
    assert_eq!(got.groups[0].centers_deg.len(), 5);
    f.groups.push(pure("edge", 23., 1.));
    f.rejected("GROUP");
    f.groups[1].id.clear();
    f.rejected("GROUP");
}

#[test]
fn invalid_inputs_or_extreme_weights_do_not_become_silent_masks() {
    let mut f = Fixture::new(80, vec![doublet("pair", 26.)]);
    f.held[2] = true;
    for sigma in [0., -1., f64::INFINITY, f64::NAN] {
        f.sigma[2] = sigma;
        f.rejected("INPUT");
    }
    f.sigma[2] = 1.;
    f.sigma[0] = f64::MIN_POSITIVE;
    f.rejected("NUMERIC");
    f.sigma[0] = 1.;
    f.y[2] = f64::INFINITY;
    f.rejected("INPUT");
    f.y[2] = 0.;
    f.bg[7] = -1.;
    f.rejected("INPUT");
    f.bg[7] = 3.;
    f.x[2] = f.x[1];
    f.rejected("INPUT");
    f.x[2] = 0.5 * (f.x[1] + f.x[3]);
    f.held.fill(true);
    f.rejected("TRAIN");
    f.held.fill(false);
    f.y.fill(0.);
    f.rejected("TRAIN");
    f.held.pop();
    f.rejected("INPUT");
}

#[test]
fn a_large_request_is_refused_before_any_truncated_fit() {
    let groups = |n| {
        (0..n)
            .map(|i| doublet(&format!("g{i}"), 25. + i as f64 / 100.))
            .collect()
    };
    Fixture::new(5275, groups(300)).rejected("LIMIT");
    Fixture::new(5275, groups(151)).rejected("LIMIT");
    Fixture::new(50001, groups(1)).rejected("LIMIT");
    Fixture::new(41, groups(42)).rejected("TRAIN");
    Fixture::new(39, groups(1)).rejected("TRAIN");
    Fixture::new(321, vec![]).rejected("LIMIT");
}

#[test]
fn silent_underflow_in_one_weighted_design_row_is_not_a_valid_fit() {
    let mut f = Fixture::new(81, vec![pure("tail", 22., 0.)]);
    let c = literal(&f.groups[0], f.x[0]);
    assert!(c > 0. && c / f64::MAX == 0.);
    f.sigma[0] = f64::MAX;
    f.rejected("NUMERIC");
}

#[test]
fn a_nonzero_residual_must_not_look_like_a_perfect_held_rms() {
    let mut f = Fixture::new(81, vec![pure("tail", 22., 1.)]);
    f.sigma.fill(1.);
    f.y.fill(1.);
    f.bg.fill(1.);
    f.held[..9].fill(true);
    f.y[..9].fill(0.);
    f.bg[..9].fill(0.);
    f.bg[0] = f64::from_bits(1);
    f.rejected("NUMERIC");
}

#[test]
fn certification_must_apply_to_the_returned_areas_not_only_the_scaled_unknowns() {
    let mut f = Fixture::new(81, vec![pure("tiny", 25., 1.)]);
    let peak = &mut f.groups[0].lines[0];
    peak.center_deg = f.x[20];
    peak.fwhm_deg = 0.045;
    f.y.fill(1.);
    f.bg.fill(1.);
    f.sigma.fill(1.);
    f.bg[20] = 0.;
    f.y[20] = f64::from_bits(1);
    // The representable optimum in the solver's scaled variables would
    // become zero when converted back to integrated area. Reject this
    // scale before solving.
    f.rejected("NUMERIC");
}

#[test]
fn distinct_profiles_cannot_use_held_information_to_restore_rank() {
    let mut f = Fixture::new(200, vec![pure("one", 30., 0.4), pure("two", 30., 0.4)]);
    // Low sides are proportional; only the held high sides split the pair.
    f.groups[1].lines[0].eta_high = 0.98;
    assert!(fit_v1(f.request()).is_ok());
    for (held, &x) in f.held.iter_mut().zip(&f.x) {
        *held = x >= 30.;
    }
    f.rejected("RANK");
}

#[test]
fn zero_grid_origin_is_allowed_and_identity_preserves_exact_source_bits() {
    let mut f = Fixture::new(91, vec![pure("first", 25., 0.)]);
    f.x[0] = 0.;
    let first = fit_v1(f.request()).unwrap();
    f.groups[0].lines[0].eta_low = -0.;
    let second = fit_v1(f.request()).unwrap();
    assert_eq!(first.projected, second.projected);
    assert_ne!(first.request_sha256, second.request_sha256);
    f.groups[0].id = "new-id".into();
    let renamed = fit_v1(f.request()).unwrap();
    assert_ne!(renamed.request_sha256, second.request_sha256);
}

#[test]
fn an_area_that_rounds_away_in_the_returned_fit_cannot_claim_convergence() {
    let mut f = Fixture::new(41, vec![pure("rounding", 20.2, 1.)]);
    f.x = (0..41).map(|i| 20. + i as f64 * 0.01).collect();
    f.bg.fill(1.);
    f.y.fill(1.);
    f.y[20] = 1_f64.next_up();
    f.sigma.fill(1.);
    f.rejected("KKT");
}

#[test]
fn nearly_identical_columns_can_pass_plain_kkt_with_a_completely_wrong_area() {
    let mut f = Fixture::new(401, vec![pure("one", 22., 1.), pure("two", 22.000060, 1.)]);
    f.x = (0..401).map(|i| 20. + i as f64 * 0.01).collect();
    f.bg.fill(0.);
    f.sigma.fill(1.);
    for (i, &x) in f.x.iter().enumerate() {
        f.y[i] = 0.8 * literal(&f.groups[0], x) + 0.2 * literal(&f.groups[1], x);
    }
    // Normalized condition ~9191. The first active group alone satisfies
    // the unadjusted KKT tolerance, but wrongly zeros the second group.
    f.rejected("CONDITION");
    // A similar, still highly correlated pair with both areas certified.
    f.groups[1].lines[0].center_deg = 22.0003;
    for (i, &x) in f.x.iter().enumerate() {
        f.y[i] = 0.8 * literal(&f.groups[0], x) + 0.2 * literal(&f.groups[1], x);
    }
    let report = fit_v1(f.request()).unwrap();
    check(report.groups[0].area, 0.8, 1e-6);
    check(report.groups[1].area, 0.2, 1e-6);
}

#[test]
fn subnormal_standardized_counts_cannot_round_a_seventy_percent_rwp_to_one_hundred() {
    let mut f = Fixture::new(81, vec![pure("shape", 25., 1.)]);
    f.y.fill(1.);
    f.bg.fill(1.);
    f.held[..2].fill(true);
    f.sigma[..2].fill(2_f64.powi(1023));
    f.y[..2].fill(2_f64.powi(-51));
    f.bg[0] = 0.;
    f.bg[1] = f.y[1];
    // Both held observations become the smallest subnormal after weighting.
    // Only the first has any residual, so the exact Rwp is 100/sqrt(2).
    f.rejected("NUMERIC");
}

fn ratio(value: TrainingSupport) -> f64 {
    let TrainingSupport::Ratio(r) = value else {
        panic!("expected a representable ratio")
    };
    assert!(r.is_normal() && r > 0. && r <= 1.);
    r
}

// Literal column, including cross terms between the lines of a group.
// Direct squares are safe for the moderate-sized fixtures using this helper.
fn reference_support(f: &Fixture, group: &Group) -> f64 {
    let (mut train, mut full) = (0., 0.);
    for (i, &x) in f.x.iter().enumerate() {
        let w = (literal(group, x) / f.sigma[i]).powi(2);
        full += w;
        if !f.held[i] {
            train += w;
        }
    }
    (train / full).sqrt()
}

#[test]
fn support_distinguishes_a_held_peak_from_balanced_overlapping_groups_even_at_zero_area() {
    let mut f = Fixture::new(
        801,
        vec![
            doublet("a", 24.),
            doublet("b", 24.03),
            pure("hidden", 30., 0.),
        ],
    );
    f.y.clone_from(&f.bg);
    for (i, &x) in f.x.iter().enumerate() {
        f.held[i] = i % 2 == 0 || (x - 30.).abs() < 1.5;
    }
    let report = fit_v1(f.request()).unwrap();
    assert_eq!(report.groups.len(), 3);
    assert_eq!(report.correlations.len(), 1);
    for (i, g) in report.groups.iter().enumerate() {
        assert_eq!(g.area, 0.);
        let observed = ratio(g.training_support);
        let expected = reference_support(&f, &f.groups[i]);
        check(observed / expected, 1., 2e-13);
        if i == 2 {
            assert!(observed < 1e-16);
        } else {
            assert!((0.69..0.72).contains(&observed));
        }
    }
}

#[test]
fn overflowing_held_column_only_makes_an_unrepresentable_ratio_unavailable() {
    let mut f = Fixture::new(81, vec![pure("strong", 28., 1.)]);
    let h = 40;
    f.groups[0].lines[0].center_deg = f.x[h];
    f.y.clone_from(&f.bg);
    f.held[h] = true;
    f.y[h] = 0.;
    f.bg[h] = 0.;
    f.sigma.fill(2_f64.powi(-300));
    f.sigma[h] = f64::from_bits(1 << 44); // 2^-1030
    let c = |x| literal(&f.groups[0], x);
    assert!((c(f.x[h]) / f.sigma[h]).is_infinite());
    let train =
        f.x.iter()
            .enumerate()
            .filter(|(i, _)| *i != h)
            .map(|(_, x)| c(*x).powi(2))
            .sum::<f64>()
            .sqrt();
    // The full norm is dominated by the held center to better than one ULP.
    let expected = (train / c(f.x[h])) * (f.sigma[h] / f.sigma[0]);
    let good = fit_v1(f.request()).unwrap();
    check(ratio(good.groups[0].training_support) / expected, 1., 1e-14);

    f.sigma.fill(2_f64.powi(480));
    for held_sigma in [2_f64.powi(-555), f64::from_bits(1)] {
        // A subnormal ratio and one smaller than any nonzero f64.
        f.sigma[h] = held_sigma;
        let got = fit_v1(f.request()).unwrap();
        assert_eq!(
            got.groups[0].training_support,
            TrainingSupport::Unrepresentable
        );
        assert_eq!(got.groups[0].area, 0.);
        assert_eq!(got.fitted, f.y);
        assert_eq!(got.held_out.unwrap().rms_sigma, 0.);
    }
}

#[test]
fn a_subnormal_held_gaussian_ordinate_can_have_appreciable_weight() {
    let mut f = Fixture::new(81, vec![pure("g", 28., 0.)]);
    let h = 8;
    f.groups[0].lines[0].center_deg = f.x[h] + 0.195 * (715. / LN_2).sqrt();
    f.y.clone_from(&f.bg);
    f.y[h] = 0.;
    f.bg[h] = 0.;
    f.held[h] = true;
    f.sigma[h] = literal(&f.groups[0], f.x[h]);
    assert!(f.sigma[h].is_subnormal());
    let expected = reference_support(&f, &f.groups[0]);
    assert!(expected < 0.999);
    let got = fit_v1(f.request()).unwrap();
    check(ratio(got.groups[0].training_support), expected, 1e-12);
}

#[test]
fn many_small_design_terms_collectively_matter_even_if_each_is_below_one_ulp() {
    let n = 12_002;
    let mut f = Fixture::new(n, vec![pure("uneven", 24., 1.)]);
    f.y.clone_from(&f.bg);
    f.held[n - 1] = true;
    for (i, &x) in f.x.iter().enumerate() {
        // Unit weight at each end, a sequence of 2^-27 terms in between.
        let weight = if i == 0 || i == n - 1 {
            1.
        } else {
            2_f64.powi(-27)
        };
        f.sigma[i] = literal(&f.groups[0], x) / weight;
    }
    let small = (n - 2) as f64 * 2_f64.powi(-54);
    let expected = ((1. + small) / (2. + small)).sqrt();
    let got = fit_v1(f.request()).unwrap();
    check(ratio(got.groups[0].training_support), expected, 1e-14);
}

#[test]
fn joint_holdout_gain_detects_overlapping_directions_without_changing_the_fit() {
    use apio_xrd::decomposition::physical_pawley::{
        JointHoldoutGain, fit_with_joint_holdout_gain_v1,
    };

    let groups = [21.91, 22.09]
        .into_iter()
        .enumerate()
        .map(|(i, c)| {
            let mut group = pure(&format!("G{i}"), c, 1.);
            group.lines[0].fwhm_deg = 0.08;
            group
        })
        .collect();
    let mut f = Fixture::new(401, groups);
    f.x = (0..401).map(|i| 20. + i as f64 * 0.01).collect();
    f.held = f.x.iter().map(|x| (20.55..=23.45).contains(x)).collect();
    let norm = |held: bool| {
        f.x.iter()
            .zip(&f.held)
            .filter(|(_, h)| **h == held)
            .map(|(&x, _)| literal(&f.groups[0], x))
            .fold(0.0_f64, f64::hypot)
    };
    let held_sigma = norm(true) / norm(false);
    for (i, &x) in f.x.iter().enumerate() {
        f.sigma[i] = if f.held[i] { held_sigma } else { 1. };
        f.y[i] = f.bg[i] + 8. * literal(&f.groups[0], x);
    }
    let plain = fit_v1(f.request()).unwrap();
    let (opt, gain) = fit_with_joint_holdout_gain_v1(f.request()).unwrap();
    assert_eq!(format!("{plain:?}"), format!("{opt:?}"));
    assert!(
        matches!(gain, JointHoldoutGain::Ratio(a) if (5.8..6.2).contains(&a)),
        "{gain:?}"
    );

    let gains = |r| fit_with_joint_holdout_gain_v1(r).unwrap().1;
    let changed: Vec<_> =
        f.y.iter()
            .zip(&f.held)
            .map(|(&y, &held)| y + if held { 500. } else { 0. })
            .collect();
    assert_eq!(
        gains(Request {
            intensity: &changed,
            ..f.request()
        }),
        gain
    );
    let common_sigma: Vec<_> = f.sigma.iter().map(|s| s * 8.).collect();
    assert_eq!(
        gains(Request {
            sigma: &common_sigma,
            ..f.request()
        }),
        gain
    );
    let held_weights: Vec<_> = f
        .sigma
        .iter()
        .zip(&f.held)
        .map(|(&s, &held)| if held { s / 8. } else { s })
        .collect();
    match (
        gain,
        gains(Request {
            sigma: &held_weights,
            ..f.request()
        }),
    ) {
        (JointHoldoutGain::Ratio(a), JointHoldoutGain::Ratio(b)) => check(b / a, 8., 1e-12),
        (_, b) => panic!("missing held weight response: {b:?}"),
    }
}

#[test]
fn joint_holdout_distinguishes_no_rows_zero_gain_and_unrepresentable_gain() {
    use apio_xrd::decomposition::physical_pawley::{
        JointHoldoutGain, fit_with_joint_holdout_gain_v1,
    };

    let mut f = Fixture::new(401, vec![pure("Gaussian", 22., 0.)]);
    f.y.clone_from(&f.bg);
    let (plain, gain) = fit_with_joint_holdout_gain_v1(f.request()).unwrap();
    assert_eq!(gain, JointHoldoutGain::NoHoldout);
    assert_eq!(
        format!("{plain:?}"),
        format!("{:?}", fit_v1(f.request()).unwrap())
    );

    f.held[400] = true;
    let (_, zero) = fit_with_joint_holdout_gain_v1(f.request()).unwrap();
    assert_eq!(zero, JointHoldoutGain::Ratio(0.));

    f.held[400] = false;
    f.groups[0] = pure("Lorentzian", f.x[50], 1.);
    f.held[50] = true;
    f.sigma.fill(1e130);
    f.sigma[50] = 5e-311;
    f.bg[50] = 0.;
    f.y[50] = 0.;
    let (report, extreme) = fit_with_joint_holdout_gain_v1(f.request()).unwrap();
    assert_eq!(extreme, JointHoldoutGain::Unrepresentable);
    assert_eq!(
        format!("{report:?}"),
        format!("{:?}", fit_v1(f.request()).unwrap())
    );
}

#[test]
fn joint_holdout_rescales_representable_gain_with_one_extreme_held_row() {
    use apio_xrd::decomposition::physical_pawley::{
        JointHoldoutGain, fit_with_joint_holdout_gain_v1,
    };

    let mut f = Fixture::new(81, vec![pure("Lorentzian", 28., 1.)]);
    let h = 40;
    f.y.clone_from(&f.bg);
    f.bg[h] = 0.;
    f.y[h] = 0.;
    f.held[h] = true;
    f.sigma.fill(2_f64.powi(-300));
    f.sigma[h] = f64::from_bits(1 << 44);
    let ordinate = |x| literal(&f.groups[0], x);
    assert!((ordinate(f.x[h]) / f.sigma[h]).is_infinite());
    let norm =
        f.x.iter()
            .zip(&f.held)
            .filter(|(_, h)| !**h)
            .map(|(&x, _)| ordinate(x))
            .fold(0.0_f64, f64::hypot);
    let expected = (ordinate(f.x[h]) / norm) * (f.sigma[0] / f.sigma[h]);
    let (report, gain) = fit_with_joint_holdout_gain_v1(f.request()).unwrap();
    assert_eq!(report.groups[0].area, 0.);
    match gain {
        JointHoldoutGain::Ratio(a) => check(a / expected, 1., 1e-12),
        _ => panic!("representable extreme ratio unavailable: {gain:?}"),
    }
}

use apio_xrd::least_squares::{SolverOptions, StopReason, minimize, nonnegative};
use apio_xrd::parameters::ParameterSpec;

fn p(id: &str, value: f64, lower: f64, upper: f64) -> ParameterSpec {
    ParameterSpec {
        id: id.into(),
        label: id.into(),
        unit: "1".into(),
        value,
        lower,
        upper,
        scale: 1.,
        refine: true,
    }
}
#[test]
fn nonnegative_projection_recovers_scales_and_respects_the_active_set() {
    let r = nonnegative(&[&[1., 0., 0.], &[0., 1., 0.]], &[2., -3., 4.]).unwrap();
    assert!((r.coefficients[0] - 2.).abs() < 1e-10);
    assert_eq!(r.coefficients[1], 0.);
    assert!((r.sse - 25.).abs() < 1e-10);
    let r = nonnegative(&[&[1., 1.], &[1., 1.]], &[4., 4.]).unwrap();
    assert!((r.coefficients.iter().sum::<f64>() - 4.).abs() < 1e-10);
    assert!(r.sse < 1e-20);
}
#[test]
fn projection_handles_near_collinearity_scales_and_zero_columns() {
    let r = nonnegative(
        &[&[1e12, 0., 0.], &[0., 1e-12, 0.], &[0., 0., 0.]],
        &[2., 3., 1.],
    )
    .unwrap();
    assert!((r.coefficients[0] / 2e-12 - 1.).abs() < 1e-10);
    assert!((r.coefficients[1] / 3e12 - 1.).abs() < 1e-10);
    assert_eq!(r.coefficients[2], 0.);
    assert!((r.sse - 1.).abs() < 1e-10);
    let r = nonnegative(
        &[&[1., 1., 1.], &[1., 1. + 1e-7, 1. - 1e-7]],
        &[5., 5. + 3e-7, 5. - 3e-7],
    )
    .unwrap();
    assert!(
        (r.coefficients[0] - 2.).abs() < 1e-6 && (r.coefficients[1] - 3.).abs() < 1e-6,
        "coefficients {:?}, SSE {}",
        r.coefficients,
        r.sse
    );
    assert!(r.sse < 1e-23);
    assert!(nonnegative(&[&[1.]], &[1., 2.]).is_err());
    assert!(nonnegative(&[&[f64::NAN]], &[1.]).is_err());
}
#[test]
fn bounded_solver_recovers_a_correlated_quadratic_and_a_boundary() {
    let params = vec![p("x", 0., -5., 5.), p("y", 0., -5., 5.)];
    let r = minimize(
        &params,
        |v| {
            Ok(vec![
                v[0] + 2. * v[1] - 5.,
                2. * v[0] + v[1] - 4.,
                v[0] - 1.,
            ])
        },
        SolverOptions::default(),
    )
    .unwrap();
    assert!((r.values[0] - 1.).abs() < 1e-6 && (r.values[1] - 2.).abs() < 1e-6);
    assert_eq!(r.rank, 2);
    assert!(r.sse < 1e-12);
    let r = minimize(
        &[p("x", 0., -1., 1.)],
        |v| Ok(vec![v[0] - 3.]),
        SolverOptions::default(),
    )
    .unwrap();
    assert_eq!(r.values, vec![1.]);
    assert_eq!(r.active_bounds, vec![0]);
    assert!(r.correlations.is_none());
}
#[test]
fn solver_handles_fixed_variables_nonlinearity_and_singular_information() {
    let fixed = ParameterSpec {
        refine: false,
        ..p("x", 2., 0., 4.)
    };
    let r = minimize(&[fixed], |v| Ok(vec![v[0] - 3.]), SolverOptions::default()).unwrap();
    assert_eq!(r.values, vec![2.]);
    assert_eq!(r.stop, StopReason::Fixed);
    let r = minimize(
        &[p("x", -1.2, -3., 3.), p("y", 1., -3., 3.)],
        |v| Ok(vec![10. * (v[1] - v[0] * v[0]), 1. - v[0]]),
        SolverOptions::default(),
    )
    .unwrap();
    assert!(
        (r.values[0] - 1.).abs() < 1e-5 && (r.values[1] - 1.).abs() < 1e-5,
        "{:?}",
        r
    );
    let r = minimize(
        &[p("x", 0., -5., 5.), p("y", 0., -5., 5.)],
        |v| Ok(vec![v[0] + v[1] - 2., 2. * (v[0] + v[1] - 2.)]),
        SolverOptions::default(),
    )
    .unwrap();
    assert_eq!(r.rank, 1);
    assert!(r.correlations.is_none());
}
#[test]
fn solver_reports_limits_and_rejects_bad_residuals() {
    let parameters = [p("x", -1.2, -3., 3.), p("y", 1., -3., 3.)];
    let options = SolverOptions {
        max_iterations: 1,
        ..Default::default()
    };
    let r = minimize(
        &parameters,
        |v| Ok(vec![10. * (v[1] - v[0] * v[0]), 1. - v[0]]),
        options,
    )
    .unwrap();
    assert_eq!(r.stop, StopReason::IterationLimit);
    assert!(
        minimize(
            &parameters,
            |_| Ok(vec![f64::NAN]),
            SolverOptions::default()
        )
        .is_err()
    );
    assert!(minimize(&parameters, |_| Ok(vec![]), SolverOptions::default()).is_err());
}

#[test]
fn active_bound_does_not_block_descent_in_another_coordinate() {
    let r = minimize(
        &[p("x", 1., -5., 1.), p("y", 1., -5., 1.)],
        |v| Ok(vec![v[0] - v[1] - 1., v[0] - 3.]),
        SolverOptions::default(),
    )
    .unwrap();
    assert!(
        (r.values[0] - 1.).abs() < 1e-8 && r.values[1].abs() < 1e-6,
        "{r:?}"
    );
    assert!((r.sse - 4.).abs() < 1e-10);
    assert_eq!(r.active_bounds, vec![0]);
}

#[test]
fn uniform_weight_scale_preserves_solution_rank_and_correlations() {
    for scale in [1., 1e-9, 1e-30, 1e30] {
        let r = minimize(
            &[p("x", 0., -5., 5.)],
            |v| Ok(vec![scale * (v[0] - 2.)]),
            SolverOptions::default(),
        )
        .unwrap();
        assert!((r.values[0] - 2.).abs() < 1e-7, "scale {scale}: {r:?}");
        assert_eq!(r.rank, 1);
        assert_eq!(r.correlations, Some(vec![vec![1.]]));
        assert!((r.residual[0] / scale).abs() < 1e-7);
    }
}

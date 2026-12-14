use crate::parameters::{ParameterRegistry, ParameterSpec};
use anyhow::{Result, ensure};
use nalgebra::{DMatrix, DVector};
use serde::Serialize;

#[derive(Clone, Copy)]
pub struct SolverOptions {
    pub max_iterations: usize,
    pub gradient_tolerance: f64,
    pub step_tolerance: f64,
    pub objective_tolerance: f64,
}
impl Default for SolverOptions {
    fn default() -> Self {
        Self {
            max_iterations: 100,
            gradient_tolerance: 1e-8,
            step_tolerance: 1e-9,
            objective_tolerance: 1e-11,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum StopReason {
    Gradient,
    Step,
    Objective,
    IterationLimit,
    Stalled,
    Fixed,
}
#[derive(Debug)]
pub struct SolverResult {
    pub values: Vec<f64>,
    pub residual: Vec<f64>,
    pub sse: f64,
    pub iterations: usize,
    pub evaluations: usize,
    pub stop: StopReason,
    pub rank: usize,
    pub condition: Option<f64>,
    pub active_bounds: Vec<usize>,
    pub correlations: Option<Vec<Vec<f64>>>,
}

fn checked(
    evaluate: &mut impl FnMut(&[f64]) -> Result<Vec<f64>>,
    values: &[f64],
    evaluations: &mut usize,
    rows: Option<usize>,
) -> Result<Vec<f64>> {
    *evaluations += 1;
    let r = evaluate(values)?;
    ensure!(
        !r.is_empty()
            && r.len() <= 250_000
            && rows.is_none_or(|n| n == r.len())
            && r.iter().all(|v| v.is_finite())
            && r.iter().map(|v| v * v).sum::<f64>().is_finite(),
        "XRD_RESIDUAL_INVALID"
    );
    Ok(r)
}
fn physical(registry: &ParameterRegistry, z: &[f64]) -> Result<Vec<f64>> {
    registry.resolve(
        &z.iter()
            .zip(registry.independent())
            .map(|(z, p)| (p.value + z * p.scale).clamp(p.lower, p.upper))
            .collect::<Vec<_>>(),
    )
}
fn derivative(
    registry: &ParameterRegistry,
    z: &[f64],
    residual: &[f64],
    evaluate: &mut impl FnMut(&[f64]) -> Result<Vec<f64>>,
    evaluations: &mut usize,
) -> Result<DMatrix<f64>> {
    let p = registry.independent();
    let mut j = DMatrix::zeros(residual.len(), p.len());
    for col in 0..p.len() {
        let h = 1e-5 * (1. + z[col].abs());
        let lower = ((p[col].lower - p[col].value) / p[col].scale).max(z[col] - h);
        let upper = ((p[col].upper - p[col].value) / p[col].scale).min(z[col] + h);
        ensure!(upper > lower, "XRD_DERIVATIVE_INTERVAL");
        let mut zl = z.to_vec();
        zl[col] = lower;
        let mut zh = z.to_vec();
        zh[col] = upper;
        let low = if lower == z[col] {
            residual.to_vec()
        } else {
            checked(
                evaluate,
                &physical(registry, &zl)?,
                evaluations,
                Some(residual.len()),
            )?
        };
        let high = if upper == z[col] {
            residual.to_vec()
        } else {
            checked(
                evaluate,
                &physical(registry, &zh)?,
                evaluations,
                Some(residual.len()),
            )?
        };
        for row in 0..residual.len() {
            j[(row, col)] = (high[row] - low[row]) / (upper - lower);
        }
    }
    ensure!(j.iter().all(|v| v.is_finite()), "XRD_DERIVATIVE_INVALID");
    Ok(j)
}

pub fn minimize(
    parameters: &[ParameterSpec],
    mut evaluate: impl FnMut(&[f64]) -> Result<Vec<f64>>,
    options: SolverOptions,
) -> Result<SolverResult> {
    ensure!(
        (1..=200).contains(&options.max_iterations)
            && [
                options.gradient_tolerance,
                options.step_tolerance,
                options.objective_tolerance
            ]
            .iter()
            .all(|v| v.is_finite() && *v > 0.),
        "XRD_SOLVER_OPTIONS"
    );
    let registry = ParameterRegistry::new(parameters.to_vec(), &[], &[])?;
    let params = registry.independent();
    let n = params.len();
    let mut z = vec![0.; n];
    let mut evaluations = 0;
    let mut residual = checked(
        &mut evaluate,
        &physical(&registry, &z)?,
        &mut evaluations,
        None,
    )?;
    // One fixed normalization preserves every relative observation weight while
    // keeping stopping, damping and information tests independent of its units.
    let residual_scale = residual.iter().map(|v| v.abs()).fold(0., f64::max);
    let residual_scale = if residual_scale > 0. {
        residual_scale
    } else {
        1.
    };
    for r in &mut residual {
        *r /= residual_scale;
    }
    let mut scaled_evaluate = |values: &[f64]| {
        let r = evaluate(values)?;
        ensure!(
            r.iter().all(|v| v.is_finite()) && r.iter().map(|v| v * v).sum::<f64>().is_finite(),
            "XRD_RESIDUAL_INVALID"
        );
        Ok(r.into_iter().map(|v| v / residual_scale).collect())
    };
    let mut sse = residual.iter().map(|v| v * v).sum::<f64>();
    let mut stop = if n == 0 {
        StopReason::Fixed
    } else {
        StopReason::IterationLimit
    };
    let mut iterations = 0;
    let mut damping = 1e-3_f64;
    for iteration in 0..if n == 0 { 0 } else { options.max_iterations } {
        iterations = iteration + 1;
        let jac = derivative(
            &registry,
            &z,
            &residual,
            &mut scaled_evaluate,
            &mut evaluations,
        )?;
        let rv = DVector::from_column_slice(&residual);
        let gradient = jac.transpose() * &rv;
        let mut projected = 0_f64;
        let mut movable = Vec::new();
        for i in 0..n {
            let lo = (params[i].lower - params[i].value) / params[i].scale;
            let hi = (params[i].upper - params[i].value) / params[i].scale;
            let outward = (z[i] <= lo + 1e-12 && gradient[i] > 0.)
                || (z[i] >= hi - 1e-12 && gradient[i] < 0.);
            if !outward {
                movable.push(i);
                let norm = jac.column(i).norm() * sse.sqrt();
                if norm > 0. {
                    projected = projected.max(gradient[i].abs() / norm);
                }
            }
        }
        if projected <= options.gradient_tolerance {
            stop = StopReason::Gradient;
            break;
        }
        let largest_column = (0..n).map(|i| jac.column(i).norm()).fold(0., f64::max);
        let diagonal: Vec<_> = movable
            .iter()
            .map(|&i| jac.column(i).norm().max(largest_column * 1e-12))
            .collect();
        let mut accepted = false;
        for _ in 0..18 {
            let m = residual.len();
            let k = movable.len();
            let a = DMatrix::from_fn(m + k, k, |row, col| {
                if row < m {
                    jac[(row, movable[col])]
                } else if row - m == col {
                    damping.sqrt() * diagonal[col]
                } else {
                    0.
                }
            });
            let qr = a.qr();
            let mut rhs = DVector::from_fn(m + k, |i, _| if i < m { -residual[i] } else { 0. });
            qr.q_tr_mul(&mut rhs);
            let Some(delta) = qr.r().solve_upper_triangular(&rhs.rows(0, k).into_owned()) else {
                damping *= 10.;
                continue;
            };
            let mut trial = z.clone();
            for (j, &i) in movable.iter().enumerate() {
                trial[i] = (z[i] + delta[j]).clamp(
                    (params[i].lower - params[i].value) / params[i].scale,
                    (params[i].upper - params[i].value) / params[i].scale,
                );
            }
            let step = DVector::from_iterator(n, trial.iter().zip(&z).map(|(a, b)| a - b));
            if step.norm() <= options.step_tolerance * (1. + DVector::from_column_slice(&z).norm())
            {
                stop = StopReason::Stalled;
                break;
            }
            let Ok(next) = checked(
                &mut scaled_evaluate,
                &physical(&registry, &trial)?,
                &mut evaluations,
                Some(m),
            ) else {
                damping *= 10.;
                continue;
            };
            let next_sse = next.iter().map(|v| v * v).sum::<f64>();
            if next_sse < sse {
                let change = sse - next_sse;
                let predicted = sse - (&rv + &jac * &step).norm_squared();
                let ratio = if predicted > 0. {
                    change / predicted
                } else {
                    0.
                };
                damping = if ratio > 0.75 {
                    (damping * 0.3).max(1e-14)
                } else if ratio < 0.25 {
                    damping * 3.
                } else {
                    damping
                };
                let small = change <= options.objective_tolerance * sse;
                z = trial;
                residual = next;
                sse = next_sse;
                accepted = true;
                if small {
                    stop = StopReason::Objective;
                }
                break;
            }
            damping *= 10.;
        }
        if stop == StopReason::Objective {
            break;
        }
        if !accepted {
            stop = StopReason::Stalled;
            break;
        }
    }
    let values = physical(&registry, &z)?;
    let active_bounds: Vec<_> = parameters
        .iter()
        .enumerate()
        .filter(|(_, p)| p.refine && p.lower < p.upper)
        .filter_map(|(i, p)| {
            let tolerance = 1e-7 * p.scale + 1e-12;
            ((values[i] - p.lower).abs() <= tolerance || (values[i] - p.upper).abs() <= tolerance)
                .then_some(i)
        })
        .collect();
    let (rank, condition, correlations) = if n == 0 {
        (0, None, None)
    } else {
        let jac = derivative(
            &registry,
            &z,
            &residual,
            &mut scaled_evaluate,
            &mut evaluations,
        )?;
        let svd = nalgebra::linalg::SVD::try_new(jac.qr().r(), false, true, 1e-15, 1000)
            .ok_or_else(|| anyhow::anyhow!("XRD_INFORMATION_DECOMPOSITION"))?;
        let largest = svd.singular_values.max();
        let cutoff = largest * 1e-8;
        let rank = svd.singular_values.iter().filter(|&&s| s > cutoff).count();
        if rank < n {
            (rank, None, None)
        } else {
            let smallest = svd.singular_values.min();
            let condition = largest / smallest;
            let vt = svd.v_t.unwrap();
            let covariance = vt.transpose()
                * DMatrix::from_diagonal(&svd.singular_values.map(|v| (largest / v).powi(2)))
                * vt;
            let correlations = active_bounds.is_empty().then(|| {
                (0..n)
                    .map(|i| {
                        (0..n)
                            .map(|j| {
                                (covariance[(i, j)]
                                    / (covariance[(i, i)] * covariance[(j, j)]).sqrt())
                                .clamp(-1., 1.)
                            })
                            .collect()
                    })
                    .collect()
            });
            (rank, Some(condition), correlations)
        }
    };
    let residual: Vec<_> = residual.into_iter().map(|v| v * residual_scale).collect();
    let sse = residual.iter().map(|v| v * v).sum();
    Ok(SolverResult {
        values,
        residual,
        sse,
        iterations,
        evaluations,
        stop,
        rank,
        condition,
        active_bounds,
        correlations,
    })
}

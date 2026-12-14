//! Bounded fixed-geometry Pawley intensity solver.
use nalgebra::{DMatrix, DVector};
use std::collections::HashMap;

const MAX_GROUPS: usize = 1024;
const MAX_POINTS: usize = 50_000;
const MAX_ELEMENTS: usize = 8_000_000;
const MAX_ACTIVE: usize = 256;
const MAX_SOLVES: usize = 512;
const MAX_PAIRS: usize = 65_536;
const WORK: u64 = 4_000_000_000;
const KKT: f64 = 1e-8;

pub(super) struct Output {
    pub(super) areas: Vec<f64>,
    pub(super) relative_kkt: f64,
    #[cfg(test)]
    weighted_residual_norm: f64,
    pub(super) active_max: usize,
    pub(super) passes: usize,
    pub(super) solves: usize,
    pub(super) cached_pairs: usize,
    pub(super) fallbacks: usize,
    pub(super) work: u64,
}

pub(super) fn bounds(n: usize, g: usize) -> Result<(), &'static str> {
    if n == 0 || g == 0 || n > MAX_POINTS || g > MAX_GROUPS || n * g > MAX_ELEMENTS {
        return Err("dimension limit");
    }
    Ok(())
}

fn spend(left: &mut u64, cost: u64) -> Result<(), &'static str> {
    *left = left.checked_sub(cost).ok_or("work limit")?;
    Ok(())
}

fn dot(x: &[f64], y: &[f64]) -> f64 {
    x.iter().zip(y).map(|(a, b)| a * b).sum()
}

pub(super) fn solve(
    mut columns: Vec<Vec<f64>>,
    target: &[f64],
    mut cancelled: impl FnMut() -> bool,
) -> Result<Output, &'static str> {
    let (n, g) = (target.len(), columns.len());
    bounds(n, g)?;
    let check = |cancelled: &mut dyn FnMut() -> bool| {
        if cancelled() {
            Err("cancelled")
        } else {
            Ok(())
        }
    };
    check(&mut cancelled)?;
    if !target.iter().all(|v| v.is_finite()) {
        return Err("nonfinite/bad input");
    }
    let mut budget = WORK;
    let mut scales = Vec::with_capacity(g);
    let mut rhs = Vec::with_capacity(g);
    spend(&mut budget, (3 * n * g) as u64)?;
    for c in &mut columns {
        check(&mut cancelled)?;
        if c.len() != n {
            return Err("nonfinite/bad input");
        }
        let mut norm = dot(c, c).sqrt();
        if !norm.is_finite() || norm == 0. {
            // Pure Gaussian tails can be nonzero even when their squares
            // underflow. Scale first rather than discard or reject them.
            if !c.iter().all(|v| v.is_finite()) {
                return Err("nonfinite/bad input");
            }
            let peak = c.iter().map(|v| v.abs()).fold(0., f64::max);
            if peak > 0. {
                spend(&mut budget, (3 * n) as u64)?;
                norm = peak * c.iter().map(|v| (v / peak).powi(2)).sum::<f64>().sqrt();
            }
            if !norm.is_finite() {
                return Err("nonfinite/bad input");
            }
        }
        if norm > 0. {
            for v in c.iter_mut() {
                *v /= norm;
            }
        }
        let d = dot(c, target);
        if !d.is_finite() {
            return Err("nonfinite/bad input");
        }
        rhs.push(d);
        scales.push(norm);
    }
    let scale = rhs.iter().map(|x| x.abs()).fold(0., f64::max);
    let mut x = vec![0.; g];
    let mut residual = vec![0.; n];
    let mut active = Vec::new();
    let mut pairs = HashMap::new();
    let (mut peak, mut solves, mut fallbacks) = (0, 0, 0);
    for pass in 1..=MAX_SOLVES {
        check(&mut cancelled)?;
        spend(&mut budget, (n * (g + active.len() + 1)) as u64)?;
        residual.copy_from_slice(target);
        for &id in &active {
            let c: &Vec<f64> = &columns[id];
            for (r, v) in residual.iter_mut().zip(c) {
                *r -= x[id] * v;
            }
        }
        let norm2 = dot(&residual, &residual);
        if !norm2.is_finite() {
            return Err("nonfinite solution");
        }
        let mut violation: f64 = 0.;
        let mut next_grad = 0.;
        let mut next = None;
        for (j, c) in columns.iter().enumerate() {
            if j % 32 == 0 {
                check(&mut cancelled)?;
            }
            let grad = dot(c, &residual);
            if !grad.is_finite() {
                return Err("nonfinite solution");
            }
            if x[j] > 0. {
                violation = violation.max(grad.abs());
            } else {
                violation = violation.max(grad);
                if grad > next_grad {
                    next_grad = grad;
                    next = Some(j);
                }
            }
        }
        if violation <= KKT * scale {
            let areas: Vec<_> = x
                .iter()
                .zip(scales)
                .map(|(a, s)| if s > 0. { a / s } else { 0. })
                .collect();
            if !areas.iter().all(|v| v.is_finite()) {
                return Err("nonfinite solution");
            }
            return Ok(Output {
                areas,
                relative_kkt: if scale > 0. { violation / scale } else { 0. },
                #[cfg(test)]
                weighted_residual_norm: norm2.sqrt(),
                active_max: peak,
                passes: pass,
                solves,
                cached_pairs: pairs.len(),
                fallbacks,
                work: WORK - budget,
            });
        }
        // Do not call a stable curve or the absence of an entrant convergence.
        if next_grad <= KKT * scale {
            return Err("certificate failed");
        }
        active.push(next.ok_or("certificate failed")?);
        while !active.is_empty() {
            check(&mut cancelled)?;
            let k = active.len();
            if k > MAX_ACTIVE || solves == MAX_SOLVES {
                return Err("work limit");
            }
            peak = peak.max(k);
            solves += 1;
            spend(&mut budget, (k * k * (k + 1)) as u64)?;
            let mut gram = DMatrix::zeros(k, k);
            for (i, &a) in active.iter().enumerate() {
                check(&mut cancelled)?;
                for (j, &b) in active.iter().take(i + 1).enumerate() {
                    let key = (a.min(b), a.max(b));
                    let value = if let Some(&v) = pairs.get(&key) {
                        v
                    } else {
                        if pairs.len() == MAX_PAIRS {
                            return Err("work limit");
                        }
                        spend(&mut budget, n as u64)?;
                        let v = dot(&columns[a], &columns[b]);
                        pairs.insert(key, v);
                        v
                    };
                    gram[(i, j)] = value;
                    gram[(j, i)] = value;
                }
            }
            let z = if let Some(chol) = gram
                .cholesky()
                .filter(|c| (0..k).all(|i| c.l_dirty()[(i, i)] >= 1e-5))
            {
                chol.solve(&DVector::from_iterator(k, active.iter().map(|&j| rhs[j])))
            } else {
                // Use the *original* weighted columns rather than Gram for
                // nearly dependent peaks. Bound the direct SVD separately.
                if k > 64 || n * k > 1_000_000 || fallbacks == 4 {
                    return Err("direct fallback limit");
                }
                spend(&mut budget, (20 * n * k * k) as u64)?;
                fallbacks += 1;
                let block = DMatrix::from_fn(n, k, |i, j| columns[active[j]][i]);
                let svd = nalgebra::linalg::SVD::try_new(block, true, true, f64::EPSILON, 400)
                    .ok_or("ill-conditioned restricted solve")?;
                svd.solve(&DVector::from_column_slice(target), 1e-12)
                    .map_err(|_| "ill-conditioned restricted solve")?
            };
            check(&mut cancelled)?;
            if !z.iter().all(|v| v.is_finite()) {
                return Err("nonfinite solution");
            }
            let boundary = active
                .iter()
                .enumerate()
                .filter(|(i, _)| z[*i] <= 0.)
                .map(|(i, &id)| {
                    (
                        if x[id] > 0. {
                            x[id] / (x[id] - z[i])
                        } else {
                            0.
                        },
                        id,
                    )
                })
                .min_by(|a, b| a.0.total_cmp(&b.0));
            if let Some((step, hit)) = boundary {
                for (i, &id) in active.iter().enumerate() {
                    x[id] = if id == hit {
                        0.
                    } else {
                        (x[id] + step * (z[i] - x[id])).max(0.)
                    };
                }
                active.retain(|&id| x[id] > 0.);
            } else {
                for (i, &id) in active.iter().enumerate() {
                    x[id] = z[i];
                }
                break;
            }
        }
    }
    Err("work limit")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn certifies_more_than_256_groups_including_a_late_peak() {
        let n = 300;
        let mut cols = vec![vec![0.; n]; n];
        for (i, c) in cols.iter_mut().enumerate() {
            c[i] = 2.;
        }
        let mut y = vec![-1.; n];
        y[2] = 4.;
        y[299] = 5.;
        let result = solve(cols, &y, || false).unwrap();
        assert_eq!(result.areas[2], 2.);
        assert_eq!(result.areas[299], 2.5);
        assert_eq!(result.areas.iter().filter(|v| **v > 0.).count(), 2);
        assert_eq!(result.relative_kkt, 0.);
    }
    #[test]
    fn keeps_shared_fit_certified_without_claiming_unique_intensities() {
        let c = vec![1., 1., 0.];
        let result = solve(
            vec![c.clone(), c, vec![0., 1., 1.], vec![0.; 3]],
            &[2., 3., 1.],
            || false,
        )
        .unwrap();
        assert!((result.areas[0] + result.areas[1] - 2.).abs() < 1e-10);
        assert!((result.areas[2] - 1.).abs() < 1e-10);
        assert_eq!(result.areas[3], 0.);
        assert!(result.relative_kkt <= 1e-8);
    }
    #[test]
    fn refuses_cancelled_and_nonfinite_work() {
        assert_eq!(
            solve(vec![vec![1.]], &[1.], || true).err(),
            Some("cancelled")
        );
        assert_eq!(
            solve(vec![vec![f64::NAN]], &[1.], || false).err(),
            Some("nonfinite/bad input")
        );
    }
    #[test]
    fn budget_exhaustion_cannot_return_a_partial_solution() {
        let n = 257;
        let mut cols = vec![vec![0.; n]; n];
        for (i, c) in cols.iter_mut().enumerate() {
            c[i] = 1.;
        }
        assert_eq!(
            solve(cols, &vec![1.; n], || false).err(),
            Some("work limit")
        );
    }

    #[test]
    fn refuses_oversized_input_before_reading_any_column() {
        assert_eq!(bounds(50_000, 2048), Err("dimension limit"));
    }

    #[test]
    fn checks_cancellation_during_work() {
        let mut calls = 0;
        let result = solve(vec![vec![1., 0.], vec![0., 1.]], &[1., 2.], || {
            calls += 1;
            calls == 7
        });
        assert_eq!(result.err(), Some("cancelled"));
    }

    #[test]
    fn certifies_ill_conditioned_candidate_against_input_not_gram() {
        let result = solve(vec![vec![1., 0.], vec![-1., 1e-6]], &[1., 0.02], || false).unwrap();
        assert_eq!(result.fallbacks, 1);
        assert!(result.weighted_residual_norm < 1e-8);
        assert!(result.relative_kkt <= 1e-8);
    }

    #[test]
    fn scales_a_column_whose_squares_underflow() {
        let result = solve(vec![vec![1e-200]], &[1.], || false).unwrap();
        assert!((1e-200 * result.areas[0] - 1.).abs() < 1e-12);
    }
}

use anyhow::{Result, ensure};
use nalgebra::{DMatrix, DVector};

pub struct LinearSolution {
    pub coefficients: Vec<f64>,
    pub sse: f64,
}

/// QR compress the observations, then exhaust the at-most-six phase active sets.
/// Reorthogonalization and a small SVD avoid squaring the condition number.
pub fn nonnegative(columns: &[&[f64]], target: &[f64]) -> Result<LinearSolution> {
    let n = columns.len();
    let m = target.len();
    ensure!(n <= 6 && m > 0 && m <= 250_000, "XRD_LINEAR_LIMIT");
    ensure!(
        target.iter().all(|v| v.is_finite())
            && columns
                .iter()
                .all(|c| c.len() == m && c.iter().all(|v| v.is_finite())),
        "XRD_LINEAR_INPUT"
    );
    let mut q: Vec<Vec<f64>> = Vec::new();
    let mut r = DMatrix::zeros(n, n);
    let mut scales = Vec::new();
    for (j, column) in columns.iter().enumerate() {
        let largest = column.iter().map(|v| v.abs()).fold(0., f64::max);
        let norm = if largest == 0. {
            0.
        } else {
            largest
                * column
                    .iter()
                    .map(|v| (v / largest).powi(2))
                    .sum::<f64>()
                    .sqrt()
        };
        ensure!(norm.is_finite(), "XRD_LINEAR_OVERFLOW");
        scales.push(norm);
        let mut v: Vec<_> = column
            .iter()
            .map(|v| if norm > 0. { v / norm } else { 0. })
            .collect();
        for _ in 0..2 {
            for (i, basis) in q.iter().enumerate() {
                let dot = v.iter().zip(basis).map(|(a, b)| a * b).sum::<f64>();
                r[(i, j)] += dot;
                for (v, b) in v.iter_mut().zip(basis) {
                    *v -= dot * b;
                }
            }
        }
        let length = v.iter().map(|v| v * v).sum::<f64>().sqrt();
        if length > 1e-12 {
            r[(q.len(), j)] = length;
            q.push(v.into_iter().map(|v| v / length).collect());
        }
    }
    let b = DVector::from_iterator(
        q.len(),
        q.iter()
            .map(|v| v.iter().zip(target).map(|(v, y)| v * y).sum::<f64>()),
    );
    let mut coefficients = vec![0.; n];
    let mut best = b.norm_squared();
    if !q.is_empty() {
        for mask in 1usize..(1usize << n) {
            let active: Vec<_> = (0..n)
                .filter(|i| mask & (1 << i) != 0 && scales[*i] > 0.)
                .collect();
            if active.is_empty() {
                continue;
            }
            let a = DMatrix::from_fn(q.len(), active.len(), |i, j| r[(i, active[j])]);
            // A full-rank triangular solve preserves small orthogonal components
            // that an SVD may lose next to a much larger singular direction.
            let solution = if a.nrows() >= a.ncols() {
                let qr = a.clone().qr();
                let upper = qr.r();
                if upper.diagonal().iter().all(|v| v.abs() > 1e-12) {
                    let mut rhs = b.clone();
                    qr.q_tr_mul(&mut rhs);
                    upper.solve_upper_triangular(&rhs.rows(0, active.len()).into_owned())
                } else {
                    None
                }
            } else {
                None
            };
            let solution = if let Some(solution) = solution {
                solution
            } else {
                let Some(svd) = nalgebra::linalg::SVD::try_new(a.clone(), true, true, 1e-15, 1000)
                else {
                    continue;
                };
                let Ok(solution) = svd.solve(&b, 1e-12) else {
                    continue;
                };
                solution
            };
            if solution.iter().any(|v| !v.is_finite() || *v < 0.) {
                continue;
            }
            let cost = (&b - &a * &solution).norm_squared();
            if cost < best {
                best = cost;
                coefficients.fill(0.);
                for (&j, &v) in active.iter().zip(solution.iter()) {
                    coefficients[j] = v / scales[j];
                }
            }
        }
    }
    let sse = (0..m)
        .map(|i| {
            let residual = target[i]
                - columns
                    .iter()
                    .zip(&coefficients)
                    .map(|(c, s)| c[i] * s)
                    .sum::<f64>();
            residual * residual
        })
        .sum::<f64>();
    ensure!(
        sse.is_finite() && coefficients.iter().all(|v| v.is_finite()),
        "XRD_LINEAR_OVERFLOW"
    );
    Ok(LinearSolution { coefficients, sse })
}

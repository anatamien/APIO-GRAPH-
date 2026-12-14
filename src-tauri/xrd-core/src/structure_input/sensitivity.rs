//! Local, TRAIN-only numerical sensitivity at one fixed structural candidate.
use anyhow::{Context, Result, ensure};
use nalgebra::{DMatrix, DVector};

const MAX_COLUMNS: usize = 6;
const RELATIVE: f64 = 1e-8;

/// Conditional on the supplied parameter spans, weights, candidate and
/// reflection support. Not a covariance, a significance test or global identification.
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct Sensitivity {
    pub rank: usize,
    /// Spectral condition of the projected span-scaled columns at full rank.
    pub condition: Option<f64>,
    /// Whitened L2 changes before and after removing the free scale direction.
    pub raw_norms: Vec<f64>,
    pub projected_norms: Vec<f64>,
    /// Fraction of each raw norm retained; zero for a zero column.
    pub retained: Vec<f64>,
    /// Does deleting this column reduce the rank at the same numerical cutoff?
    pub independent: Vec<bool>,
}

const NUMERIC: &str = "XRD_STRUCTURE_SENSITIVITY_NUMERIC";

fn spectrum(matrix: DMatrix<f64>) -> Result<DVector<f64>> {
    let values = matrix
        .try_svd(false, false, f64::EPSILON, 256)
        .context("XRD_STRUCTURE_SENSITIVITY_SVD")?
        .singular_values;
    ensure!(values.iter().all(|v| v.is_finite() && *v >= 0.), NUMERIC);
    Ok(values)
}

/// Inputs are whitened TRAIN rows only. The first column is the change for a
/// unit *relative* scale step (fitted signal without background). Each derivative
/// is multiplied by its reviewed physical span before whitening. No sigma or
/// weights are estimated here. Caller must check differencing and boundaries.
///
/// Discard a projected column for rank if its norm is <= 1e-8 of either its
/// own raw norm or the scale norm. The residual norms remain visible. Use a
/// second cutoff of 1e-8 times the largest remaining singular value. These
/// numerical floors are not noise thresholds or evidence of useful precision.
pub(super) fn diagnose(scale_column: &[f64], derivative_columns: &[&[f64]]) -> Result<Sensitivity> {
    let (n, p) = (scale_column.len(), derivative_columns.len());
    ensure!(
        (2..=crate::MAX_POINTS).contains(&n)
            && (1..=MAX_COLUMNS).contains(&p)
            && derivative_columns.iter().all(|d| d.len() == n),
        "XRD_STRUCTURE_SENSITIVITY_SHAPE"
    );
    let columns: Vec<_> = std::iter::once(scale_column)
        .chain(derivative_columns.iter().copied())
        .collect();
    let mut peaks = Vec::with_capacity(p + 1);
    for column in &columns {
        ensure!(column.iter().all(|x| x.is_finite()), NUMERIC);
        peaks.push(column.iter().fold(0_f64, |m, v| m.max(v.abs())));
    }
    ensure!(peaks[0] > 0., "XRD_STRUCTURE_SENSITIVITY_SCALE");
    // Temporary column scaling keeps the QR safe even for extreme global
    // weight rescalings. Restore the physical ratios before taking the SVD.
    let a = DMatrix::from_fn(n, p + 1, |i, j| {
        if peaks[j] > 0. {
            columns[j][i] / peaks[j]
        } else {
            0.
        }
    });
    let scale_norm = a.column(0).norm() * peaks[0];
    let raw_norms: Vec<_> = (1..=p).map(|j| a.column(j).norm() * peaks[j]).collect();
    ensure!(
        scale_norm.is_finite() && raw_norms.iter().all(|v| v.is_finite()),
        NUMERIC
    );

    // In QR([scale D]) the first row of R holds the scale components.
    // Removing it gives (I - uuᵀ)D in an orthonormal basis, u = scale/||scale||.
    // No differences of squared norms, normal equations or n × n matrices.
    let r = a.qr().r();
    let mut projected = r.view((1, 1), (r.nrows() - 1, p)).into_owned();
    let mut projected_norms = Vec::with_capacity(p);
    let mut retained = Vec::with_capacity(p);
    let mut largest = 0_f64;
    for (j, mut col) in projected.column_iter_mut().enumerate() {
        let norm = col.norm() * peaks[j + 1];
        ensure!(norm.is_finite(), NUMERIC);
        let raw = raw_norms[j];
        projected_norms.push(norm);
        retained.push(if raw > 0. { (norm / raw).min(1.) } else { 0. });
        if norm / scale_norm.max(raw) <= RELATIVE {
            col.fill(0.);
        } else {
            largest = largest.max(peaks[j + 1]);
        }
    }
    let mut report = Sensitivity {
        rank: 0,
        condition: None,
        raw_norms,
        projected_norms,
        retained,
        independent: vec![false; p],
    };
    if largest == 0. {
        return Ok(report);
    }
    for (j, mut col) in projected.column_iter_mut().enumerate() {
        if col.iter().any(|&v| v != 0.) {
            col *= peaks[j + 1] / largest;
        }
    }
    let values = spectrum(projected.clone())?;
    let cutoff = values.max() * RELATIVE;
    let rank = |s: &DVector<f64>| s.iter().filter(|&&v| v > cutoff).count();
    report.rank = rank(&values);
    if report.rank == p {
        report.condition = Some(values.max() / values.min());
        report.independent.fill(true);
    } else if report.rank > 0 {
        // Fixed cutoff, not a new relative threshold for each submatrix.
        for (j, independent) in report.independent.iter_mut().enumerate() {
            *independent = rank(&spectrum(projected.clone().remove_column(j))?) < report.rank;
        }
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCALE: [f64; 4] = [1.; 4];
    const A: [f64; 4] = [3., 3., 1., 1.];
    const B: [f64; 4] = [3., -3., 3., -3.];

    fn near(a: f64, b: f64) {
        assert!((a - b).abs() <= 1e-11 * b.abs(), "{a} != {b}");
    }

    #[test]
    fn raw_and_projected_norms_keep_span_units_and_common_weight_scaling() {
        // Remove 2 * SCALE from A. The remaining columns are orthogonal,
        // norms 2 and 6. Unit-normalizing them would hide the condition 3.
        for factor in [1., 1e-200, 1e200] {
            let r = diagnose(
                &SCALE.map(|x| x * factor),
                &[&A.map(|x| x * factor), &B.map(|x| x * factor)],
            )
            .unwrap();
            assert_eq!(r.rank, 2);
            near(r.condition.unwrap(), 3.);
            near(r.raw_norms[0], 20_f64.sqrt() * factor);
            near(r.projected_norms[0], 2. * factor);
            near(r.projected_norms[1], 6. * factor);
            near(r.retained[0], 1. / 5_f64.sqrt());
            near(r.retained[1], 1.);
            assert_eq!(r.independent, [true, true]);
        }
    }

    #[test]
    fn common_occupancy_zero_and_tiny_changes_have_no_numerical_rank() {
        let s = [1., 2., 3., 4.];
        let r = diagnose(
            &s,
            &[
                &s.map(|i| 2. * i),
                &[0.; 4],
                &[0., 0., 1e-11, 0.],
                &[1., 2., 3., 4. + 1e-11],
            ],
        )
        .unwrap();
        assert_eq!(r.rank, 0);
        assert_eq!(r.condition, None);
        assert_eq!(r.independent, [false; 4]);
        assert!(r.retained[0] < 1e-14);
        assert_eq!(r.retained[1], 0.);
        // The shape norm is reported even though it fails the rank floor.
        near(r.projected_norms[2], 1e-11 * 0.7_f64.sqrt());
    }

    #[test]
    fn collinear_directions_are_not_individually_distinguished() {
        // C = -2 A + 5 SCALE. Only B is outside the span of the others.
        let c = [-1., -1., 3., 3.];
        let r = diagnose(&SCALE, &[&A, &B, &c]).unwrap();
        assert_eq!(r.rank, 2);
        assert_eq!(r.condition, None);
        assert_eq!(r.independent, [false, true, false]);
        assert!(r.projected_norms.iter().all(|&x| x > 1.));
        let short = diagnose(&[1., 1.], &[&[1., 0.], &[0., 1.]]).unwrap();
        assert_eq!(short.rank, 1);
        assert_eq!(short.independent, [false, false]);
    }

    #[test]
    fn close_nonzero_columns_require_a_resolved_small_singular_value() {
        let run = |e: f64| diagnose(&SCALE, &[&A, &[3. + e, 3. - e, 1. + e, 1. - e]]).unwrap();
        assert_eq!(run(1e-11).rank, 1);
        let full = run(1e-5);
        assert_eq!(full.rank, 2);
        assert!((full.condition.unwrap() / 2e5 - 1.).abs() < 1e-7);
        let one = diagnose(&SCALE, &[&A]).unwrap();
        assert_eq!(one.condition, Some(1.));
    }

    #[test]
    fn a_huge_scale_alias_and_a_zero_do_not_hide_independent_shape_changes() {
        let r = diagnose(&SCALE, &[&[0.; 4], &[1e250; 4], &B, &A]).unwrap();
        assert_eq!(r.rank, 2);
        assert_eq!(r.condition, None);
        assert_eq!(r.independent, [false, false, true, true]);
    }

    #[test]
    fn all_six_orthogonal_directions_at_the_row_budget() {
        let n = crate::MAX_POINTS;
        let columns: Vec<Vec<f64>> = (0..MAX_COLUMNS)
            .map(|j| {
                (0..n)
                    .map(|i| if (i >> j) & 1 == 0 { 1. } else { -1. })
                    .collect()
            })
            .collect();
        let d = columns.iter().map(Vec::as_slice).collect::<Vec<_>>();
        let r = diagnose(&vec![1.; n], &d).unwrap();
        assert_eq!(r.rank, MAX_COLUMNS);
        near(r.condition.unwrap(), 1.);
        assert!(r.independent.iter().all(|v| *v));
    }

    #[test]
    fn input_contract_rejects_bad_shapes_nonfinite_data_and_missing_scale() {
        for (s, cols) in [
            (&SCALE[..], vec![]),
            (&SCALE, vec![&A[..]; MAX_COLUMNS + 1]),
            (&SCALE, vec![&A[..3]]),
            (&[0.; 4], vec![&A]),
            (&[0., 1., f64::NAN, 0.], vec![&A]),
            (&SCALE, vec![&[0., 1., f64::INFINITY, 0.]]),
            (&SCALE, vec![&[f64::MAX; 4]]),
            (&[1.], vec![&[2.]]),
        ] {
            assert!(
                diagnose(s, &cols)
                    .unwrap_err()
                    .to_string()
                    .starts_with("XRD_STRUCTURE_SENSITIVITY")
            );
        }
        let long = vec![1.; crate::MAX_POINTS + 1];
        assert!(diagnose(&long, &[&long]).is_err());
    }
}

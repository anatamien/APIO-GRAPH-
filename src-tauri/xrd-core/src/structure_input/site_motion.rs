use super::ExplicitStructure;
use anyhow::{Context, Result, ensure};
use cifmi::SymOp;

const FIXED_TOL: f64 = 1e-10;
const AMBIGUOUS_TOL: f64 = 1e-7;
const PIVOT_TOL: f64 = 1e-10;

/// Local coordinate freedoms for one explicitly resolved symmetry orbit.
#[derive(Debug)]
pub struct SiteMotion<'a> {
    start: [f64; 3],
    operations: &'a [SymOp],
    stabilizer: Vec<usize>,
    basis: Vec<[f64; 3]>,
}

impl ExplicitStructure {
    pub fn site_motion(&self, index: usize) -> Result<SiteMotion<'_>> {
        let start = self
            .parsed
            .sites
            .get(index)
            .context("XRD_STRUCTURE_SITE_INDEX")?
            .position;
        let operations = &self.parsed.operations;
        let fixed = stabilizer(operations, start)?;
        let multiplicity = self.parsed.atoms.iter().filter(|a| a.site == index).count();
        ensure!(
            !fixed.is_empty() && fixed.len() * multiplicity == operations.len(),
            "XRD_STRUCTURE_SITE_ORBIT_MISMATCH"
        );
        let rows = fixed
            .iter()
            .flat_map(|&k| {
                operations[k]
                    .rotation
                    .iter()
                    .enumerate()
                    .map(|(i, r)| std::array::from_fn(|j| i64::from(r[j]) - i64::from(i == j)))
            })
            .collect();
        let basis = null_basis(rows)?;
        Ok(SiteMotion {
            start,
            operations,
            stabilizer: fixed,
            basis,
        })
    }
}

impl SiteMotion<'_> {
    /// Deterministic directions in fractional coordinates, not unit vectors.
    pub fn basis(&self) -> &[[f64; 3]] {
        &self.basis
    }

    pub fn stabilizer_count(&self) -> usize {
        self.stabilizer.len()
    }

    /// The candidate must preserve the site's stabilizer. This is not a
    /// continuous path check or an inter-site collision check.
    pub fn position_at(&self, offsets: &[f64]) -> Result<[f64; 3]> {
        ensure!(
            offsets.len() == self.basis.len()
                && offsets.iter().all(|v| v.is_finite() && v.abs() <= 0.5),
            "XRD_STRUCTURE_SITE_OFFSET"
        );
        let mut delta = [0.; 3];
        for (u, b) in offsets.iter().zip(&self.basis) {
            for (dest, component) in delta.iter_mut().zip(b) {
                *dest += u * component;
            }
        }
        ensure!(
            delta.iter().all(|v| v.is_finite() && v.abs() <= 0.5),
            "XRD_STRUCTURE_SITE_OFFSET"
        );
        let p = std::array::from_fn(|i| (self.start[i] + delta[i]).rem_euclid(1.));
        ensure!(
            stabilizer(self.operations, p)? == self.stabilizer,
            "XRD_STRUCTURE_SITE_SYMMETRY_CHANGED"
        );
        Ok(p)
    }
}

fn stabilizer(operations: &[SymOp], position: [f64; 3]) -> Result<Vec<usize>> {
    ensure!(
        position.iter().all(|v| v.is_finite()),
        "XRD_STRUCTURE_SITE_POSITION"
    );
    let mut fixed = Vec::new();
    for (i, op) in operations.iter().enumerate() {
        let mut distance = 0_f64;
        for (k, row) in op.rotation.iter().enumerate() {
            let frac = row
                .iter()
                .zip(position)
                .map(|(&r, x)| f64::from(r) * x)
                .sum::<f64>()
                + op.translation[k]
                - position[k];
            distance = distance.max((frac - frac.round()).abs());
        }
        if distance <= FIXED_TOL {
            fixed.push(i);
        } else {
            ensure!(
                distance >= AMBIGUOUS_TOL,
                "XRD_STRUCTURE_SITE_SYMMETRY_BOUNDARY"
            );
        }
    }
    Ok(fixed)
}

fn null_basis(mut rows: Vec<[i64; 3]>) -> Result<Vec<[f64; 3]>> {
    rows.retain(|row| row.iter().any(|&v| v != 0));
    rows.sort_unstable();
    rows.dedup();
    let mut reduced: Vec<_> = rows.iter().map(|r| r.map(|v| v as f64)).collect();
    let mut pivots = Vec::with_capacity(3);
    for column in 0..3 {
        let rank = pivots.len();
        let Some(p) = (rank..reduced.len()).max_by(|&a, &b| {
            reduced[a][column]
                .abs()
                .total_cmp(&reduced[b][column].abs())
        }) else {
            break;
        };
        let scale = reduced[p][column];
        if scale.abs() <= PIVOT_TOL {
            continue;
        }
        reduced.swap(rank, p);
        let pivot = reduced[rank].map(|v| v / scale);
        reduced[rank] = pivot;
        for (i, other) in reduced.iter_mut().enumerate() {
            if i == rank {
                continue;
            }
            let amount = other[column];
            for (x, y) in other.iter_mut().zip(pivot) {
                *x -= amount * y;
            }
        }
        pivots.push(column);
    }
    let mut basis = Vec::with_capacity(3 - pivots.len());
    for free in (0..3).filter(|i| !pivots.contains(i)) {
        let mut direction = [0.; 3];
        direction[free] = 1.;
        for (i, &pivot) in pivots.iter().enumerate() {
            direction[pivot] = -reduced[i][free];
        }
        ensure!(
            rows.iter().all(|row| row
                .iter()
                .zip(direction)
                .map(|(&a, b)| a as f64 * b)
                .sum::<f64>()
                .abs()
                <= PIVOT_TOL),
            "XRD_STRUCTURE_SITE_BASIS"
        );
        basis.push(direction);
    }
    Ok(basis)
}

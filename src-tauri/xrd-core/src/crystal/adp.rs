//! Fixed CIF anisotropic displacement in a reviewed cell, never refinement.
use super::{Cell, factors::reciprocal};
use anyhow::{Result, ensure};
use nalgebra::{Matrix3, Vector3};

const MAX_CONDITION: f64 = 1e8;
const STABILIZER_RELATIVE_TOL: f64 = 1e-8;

/// Fractional covariance via C = root * root transpose. Keeping the square
/// root gives a nonnegative quadratic form without cancellation.
#[derive(Clone, Copy, Debug)]
pub(crate) struct UStar {
    root: Matrix3<f64>,
}

pub(crate) fn from_cif_u(cell: Cell, raw: [f64; 6]) -> Result<UStar> {
    let metric = reciprocal(cell).map_err(|_| anyhow::anyhow!("XRD_STRUCTURE_ADP_CELL"))?;
    let [u11, u22, u33, u12, u13, u23] = raw;
    let u = Matrix3::new(u11, u12, u13, u12, u22, u23, u13, u23, u33);
    // IUCr U(ij) uses reciprocal basis *lengths*, not direct-axis lengths.
    let d = Matrix3::from_diagonal(&metric.diagonal().map(f64::sqrt));
    let c = d * u * d;
    ensure!(c.iter().all(|v| v.is_finite()), "XRD_STRUCTURE_ADP_NUMERIC");
    let l = c
        .cholesky()
        .ok_or_else(|| anyhow::anyhow!("XRD_STRUCTURE_ADP_NOT_POSITIVE_DEFINITE"))?;
    let condition = c.norm() * l.inverse().norm();
    ensure!(
        condition.is_finite() && condition <= MAX_CONDITION,
        "XRD_STRUCTURE_ADP_CONDITION"
    );
    Ok(UStar { root: l.l() })
}

pub(crate) fn rotate(u: UStar, rotation: [[i32; 3]; 3]) -> Result<UStar> {
    let r = Matrix3::from_fn(|i, j| f64::from(rotation[i][j]));
    let root = r * u.root;
    ensure!(
        root.iter().all(|v| v.is_finite()),
        "XRD_STRUCTURE_ADP_NUMERIC"
    );
    Ok(UStar { root })
}

/// Duplicate images must agree in the fractional covariance. No projection
/// onto site symmetry or averaging of measured/refined input is performed.
pub(crate) fn coincident(a: UStar, b: UStar) -> bool {
    let a = a.root * a.root.transpose();
    let b = b.root * b.root.transpose();
    let scale = a.amax().max(b.amax());
    scale.is_finite() && scale > 0. && (a - b).amax() <= STABILIZER_RELATIVE_TOL * scale
}

impl UStar {
    pub(crate) fn exponent(self, hkl: &Vector3<f64>) -> f64 {
        -2. * std::f64::consts::PI.powi(2) * (self.root.transpose() * hkl).norm_squared()
    }
}

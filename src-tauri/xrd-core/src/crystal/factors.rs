//! Fixed, reviewed, full-cell coordinates. No CIF expansion, extinction
//! classification, multiplicities, profile cutoffs or intensity corrections.
use super::{Cell, Scattering, adp::UStar, coefficients};
use nalgebra::{Matrix3, Vector3};
use std::collections::HashMap;

const MAX_ATOMS: usize = 4096;
pub(crate) const MAX_HKLS: usize = 65_536;
const MAX_TERMS: usize = 4_000_000;
pub(crate) const MAX_INDEX: u32 = 160;

#[derive(Clone, Copy, Debug)]
pub(crate) struct ExpandedAtom<'a> {
    pub element: &'a str,
    /// Canonical fractional coordinates in [0,1). Mixed sites use identical triples.
    pub fractional: [f64; 3],
    pub occupancy: f64,
    pub b_iso_a2: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Factor {
    pub hkl: [i32; 3],
    /// 1/d² in Å⁻², without a 2π convention.
    pub q2: f64,
    pub real: f64,
    pub imag: f64,
    /// |F|² for one signed index; do not treat a numerical zero as a space-group rule.
    pub intensity: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Refusal {
    Limit,
    Cell,
    NoScatterers,
    Element(usize),
    Position(usize),
    Occupancy(usize),
    Displacement(usize),
    Index(usize),
    Range(usize),
    Numeric(usize),
}

#[derive(Default)]
struct Sum {
    main: f64,
    correction: f64,
}

impl Sum {
    // Neumaier compensation for near-canceling scattering amplitudes.
    fn add(&mut self, value: f64) {
        let next = self.main + value;
        self.correction += if self.main.abs() >= value.abs() {
            (self.main - next) + value
        } else {
            (value - next) + self.main
        };
        self.main = next;
    }

    fn total(&self) -> f64 {
        self.main + self.correction
    }
}

fn phase(hkl: [i32; 3], xyz: [f64; 3]) -> (f64, f64) {
    // Reduce by the nearest quarter turn *before* multiplying by 2π.
    // This gives exact axial phases without snapping small offsets to zero.
    let mut turns = Sum::default();
    for (index, coordinate) in hkl.into_iter().zip(xyz) {
        let h = f64::from(index);
        let term = h * coordinate;
        turns.add(term);
        turns.add(h.mul_add(coordinate, -term));
    }
    let quarter = (4. * turns.main).round();
    let residual = (turns.main - 0.25 * quarter) + turns.correction;
    let (s, c) = (std::f64::consts::TAU * residual).sin_cos();
    match (quarter as i32).rem_euclid(4) {
        0 => (c, s),
        1 => (-s, c),
        2 => (-c, -s),
        _ => (s, -c),
    }
}

pub(crate) fn reciprocal(cell: Cell) -> Result<Matrix3<f64>, Refusal> {
    if ![cell.a, cell.b, cell.c]
        .iter()
        .all(|&x| x.is_finite() && x > 0.)
        || ![cell.alpha, cell.beta, cell.gamma]
            .iter()
            .all(|&x| x > 0. && x < 180.)
    {
        return Err(Refusal::Cell);
    }
    let metric = cell.direct_metric();
    if !metric.iter().all(|x| x.is_finite()) {
        return Err(Refusal::Cell);
    }
    let inverse = metric.cholesky().ok_or(Refusal::Cell)?.inverse();
    // Conditioning guard for this numerical slice, not a physical cell limit.
    let condition = metric.norm() * inverse.norm();
    if !condition.is_finite() || condition > 1e6 {
        return Err(Refusal::Cell);
    }
    Ok(inverse)
}

fn scatterers(atoms: &[ExpandedAtom<'_>]) -> Result<Vec<&'static Scattering>, Refusal> {
    let table = coefficients();
    let mut factors = Vec::with_capacity(atoms.len());
    let mut totals = HashMap::<[u64; 3], Sum>::new();
    for (i, atom) in atoms.iter().enumerate() {
        let symbol = if atom.element == "D" {
            "H"
        } else {
            atom.element
        };
        if symbol.len() > 2 {
            return Err(Refusal::Element(i));
        }
        factors.push(table.get(symbol).ok_or(Refusal::Element(i))?);
        if !atom.fractional.iter().all(|v| (0.0..1.0).contains(v)) {
            return Err(Refusal::Position(i));
        }
        if !atom.b_iso_a2.is_finite() || atom.b_iso_a2 < 0. {
            return Err(Refusal::Displacement(i));
        }
        if !(0.0..=1.0).contains(&atom.occupancy) {
            return Err(Refusal::Occupancy(i));
        }
        // An exact position can have several occupants. Do not infer identity
        // or symmetry from near-coincidence; normalize only the sign of zero.
        let key = atom
            .fractional
            .map(|v| if v == 0. { 0 } else { v.to_bits() });
        let total = totals.entry(key).or_default();
        total.add(atom.occupancy);
        if total.total() > 1. {
            return Err(Refusal::Occupancy(i));
        }
    }
    if atoms.iter().all(|a| a.occupancy == 0.) {
        return Err(Refusal::NoScatterers);
    }
    Ok(factors)
}

/// Recompute F(h) = Σ occ f₀(s²) exp(-B s²) exp(2πi h·x), s² = q²/4,
/// from the current cell and fully expanded atoms. One result per input HKL,
/// in order, or an indexed error for the whole call. No implicit Friedel mate.
/// Resource bounds are per call; no HKL × atom matrix is materialized.
pub(crate) fn evaluate(
    cell: Cell,
    atoms: &[ExpandedAtom<'_>],
    hkls: &[[i32; 3]],
) -> Result<Vec<Factor>, Refusal> {
    evaluate_with_adp(cell, atoms, hkls, None)
}

/// A supplied tensor replaces scalar B, rather than multiplying both.
pub(crate) fn evaluate_with_adp(
    cell: Cell,
    atoms: &[ExpandedAtom<'_>],
    hkls: &[[i32; 3]],
    tensors: Option<&[Option<UStar>]>,
) -> Result<Vec<Factor>, Refusal> {
    if tensors.is_some_and(|t| t.len() != atoms.len())
        || atoms.is_empty()
        || atoms.len() > MAX_ATOMS
        || hkls.is_empty()
        || hkls.len() > MAX_HKLS
        || atoms.len() > MAX_TERMS / hkls.len()
    {
        return Err(Refusal::Limit);
    }
    let metric = reciprocal(cell)?;
    let coefficients = scatterers(atoms)?;
    let mut result = Vec::with_capacity(hkls.len());
    for (i, &hkl) in hkls.iter().enumerate() {
        if hkl == [0; 3] || hkl.iter().any(|n| n.unsigned_abs() > MAX_INDEX) {
            return Err(Refusal::Index(i));
        }
        let h = Vector3::from(hkl.map(f64::from));
        let q2 = h.dot(&(metric * h));
        let s2 = 0.25 * q2;
        // 0 < sinθ/λ < 2 Å⁻¹ for this four-Gaussian parametrization:
        // https://dictionary.iucr.org/Cromer%E2%80%93Mann_coefficients
        if !(s2 > 0. && s2 < 4.) {
            return Err(Refusal::Range(i));
        }
        let (mut real, mut imag) = (Sum::default(), Sum::default());
        for (i_atom, (atom, factor)) in atoms.iter().zip(&coefficients).enumerate() {
            if atom.occupancy == 0. {
                continue;
            }
            let f0 = factor.f0(s2);
            let exponent = if let Some(u) = tensors.and_then(|table| table[i_atom]) {
                let value = u.exponent(&h);
                if !value.is_finite() || value > 0. {
                    return Err(Refusal::Numeric(i));
                }
                value
            } else {
                -atom.b_iso_a2 * s2
            };
            let amplitude = atom.occupancy * f0 * exponent.exp();
            if !amplitude.is_finite() || (amplitude == 0. && f0 != 0.) {
                return Err(Refusal::Numeric(i));
            }
            let (c, s) = phase(hkl, atom.fractional);
            real.add(amplitude * c);
            imag.add(amplitude * s);
        }
        let (real, imag) = (real.total(), imag.total());
        let intensity = real.mul_add(real, imag * imag);
        if !intensity.is_finite() || (intensity == 0. && (real != 0. || imag != 0.)) {
            return Err(Refusal::Numeric(i));
        }
        result.push(Factor {
            hkl,
            q2,
            real,
            imag,
            intensity,
        });
    }
    Ok(result)
}

#[cfg(test)]
mod tests;

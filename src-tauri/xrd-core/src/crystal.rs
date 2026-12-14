use anyhow::{Context, Result, ensure};
use cifmi::{CifOptions, Structure};
use nalgebra::{Matrix3, Vector3};
use serde::Serialize;
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::OnceLock,
};

pub(crate) mod adp;
pub(crate) mod factors;

#[derive(Clone, Copy, Debug, Serialize)]
pub struct Cell {
    pub a: f64,
    pub b: f64,
    pub c: f64,
    pub alpha: f64,
    pub beta: f64,
    pub gamma: f64,
}

impl Cell {
    pub(crate) fn direct_metric(self) -> Matrix3<f64> {
        let Self {
            a,
            b,
            c,
            alpha,
            beta,
            gamma,
        } = self;
        let ab = a * b * gamma.to_radians().cos();
        let ac = a * c * beta.to_radians().cos();
        let bc = b * c * alpha.to_radians().cos();
        Matrix3::new(a * a, ab, ac, ab, b * b, bc, ac, bc, c * c)
    }

    pub fn reciprocal(self) -> Option<Matrix3<f64>> {
        let metric = self.direct_metric();
        metric.cholesky().map(|factor| factor.inverse())
    }

    pub fn volume(self) -> f64 {
        self.direct_metric().determinant().max(0.0).sqrt()
    }
    pub fn values(self) -> [f64; 6] {
        [self.a, self.b, self.c, self.alpha, self.beta, self.gamma]
    }
    pub(crate) fn from_values(v: [f64; 6]) -> Self {
        Self {
            a: v[0],
            b: v[1],
            c: v[2],
            alpha: v[3],
            beta: v[4],
            gamma: v[5],
        }
    }
}

#[derive(Clone)]
struct Scattering {
    mass: f64,
    a: [f64; 4],
    b: [f64; 4],
    c: f64,
}
impl Scattering {
    fn f0(&self, s2: f64) -> f64 {
        self.c
            + self
                .a
                .iter()
                .zip(self.b)
                .map(|(a, b)| a * (-b * s2).exp())
                .sum::<f64>()
    }
}

fn coefficients() -> &'static HashMap<&'static str, Scattering> {
    static TABLE: OnceLock<HashMap<&str, Scattering>> = OnceLock::new();
    TABLE.get_or_init(|| {
        include_str!("it92.tsv")
            .lines()
            .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
            .map(|l| {
                let mut columns = l.split_whitespace();
                let symbol = columns.next().unwrap();
                let p: Vec<f64> = columns.map(|s| s.parse().unwrap()).collect();
                (
                    symbol,
                    Scattering {
                        mass: p[0],
                        a: [p[1], p[2], p[3], p[4]],
                        b: [p[5], p[6], p[7], p[8]],
                        c: p[9],
                    },
                )
            })
            .collect()
    })
}

pub(crate) fn element_mass_u(symbol: &str) -> Option<f64> {
    coefficients()
        .get(symbol)
        .map(|row| row.mass)
        .filter(|m| m.is_normal() && *m > 0.)
}

pub struct Phase {
    pub name: String,
    pub path: PathBuf,
    pub space_group: String,
    pub elements: Vec<String>,
    pub base: Cell,
    pub mass_u: f64,
    pub lines: Vec<Reflection>,
    pub cell_groups: Vec<Vec<usize>>,
    pub diagnostics: Vec<String>,
}

pub struct Reflection {
    pub hkl: Vector3<f64>,
    pub intensity: f64,
}

fn cell_groups(structure: &Structure, base: Cell) -> Vec<Vec<usize>> {
    let one_per_edge = || vec![vec![0], vec![1], vec![2]];
    match structure.space_group.number {
        Some(1..=2) => (0..6).map(|i| vec![i]).collect(),
        Some(3..=15) => {
            let v = base.values();
            let nonright: Vec<_> = (3..6).filter(|&i| (v[i] - 90.0).abs() > 0.1).collect();
            let unique = if nonright.len() == 1 {
                nonright.first().copied()
            } else {
                structure.operations.iter().find_map(|op| {
                    let diag = [op.rotation[0][0], op.rotation[1][1], op.rotation[2][2]];
                    if diag.iter().filter(|&&n| n == 1).count() == 1
                        && diag.iter().filter(|&&n| n == -1).count() == 2
                    {
                        diag.iter().position(|&n| n == 1).map(|n| n + 3)
                    } else {
                        None
                    }
                })
            };
            let mut g = one_per_edge();
            if let Some(i) = unique {
                g.push(vec![i]);
            }
            g
        }
        Some(16..=74) => one_per_edge(),
        Some(75..=142 | 168..=194) => vec![vec![0, 1], vec![2]],
        Some(143..=167) if (base.gamma - 120.0).abs() < 1.0 => vec![vec![0, 1], vec![2]],
        Some(143..=167)
            if (base.alpha - base.beta).abs() < 0.1 && (base.beta - base.gamma).abs() < 0.1 =>
        {
            vec![vec![0, 1, 2], vec![3, 4, 5]]
        }
        Some(195..=230) => vec![vec![0, 1, 2]],
        None if structure.operations.len() == 1 => (0..6).map(|i| vec![i]).collect(),
        _ => Vec::new(),
    }
}

impl Phase {
    pub fn same_prototype(&self, other: &Self) -> bool {
        let same_cell = self
            .base
            .values()
            .iter()
            .zip(other.base.values())
            .all(|(a, b)| (a - b).abs() < 0.002);
        if !same_cell || self.cell_groups != other.cell_groups {
            return false;
        }
        // Display names and element-substitution naming conventions are not
        // scientific evidence of equivalence. Compare the calculated structure.
        self.elements == other.elements
            && self.lines.len() == other.lines.len()
            && (self.mass_u - other.mass_u).abs() <= 1e-5 * self.mass_u
            && self.lines.iter().zip(&other.lines).all(|(a, b)| {
                a.hkl == b.hkl
                    && (a.intensity - b.intensity).abs() <= 1e-5 * a.intensity.max(b.intensity)
            })
    }

    pub fn cell(&self, params: &[f64]) -> Cell {
        let mut v = self.base.values();
        for (indices, &p) in self.cell_groups.iter().zip(params) {
            for &i in indices {
                if i < 3 {
                    v[i] *= 1.0 + p;
                } else {
                    v[i] += p;
                }
            }
        }
        Cell::from_values(v)
    }

    pub fn read(path: &Path, dmin: f64) -> Result<Self> {
        let text = std::fs::read_to_string(path).context("CIF must be UTF-8")?;
        Self::read_text(path, &text, dmin)
    }

    pub fn read_text(path: &Path, text: &str, dmin: f64) -> Result<Self> {
        ensure!(
            text.lines()
                .filter(|l| l.trim_start().to_ascii_lowercase().starts_with("data_"))
                .count()
                == 1,
            "expected one structure per CIF"
        );
        let (s, normalization) = read_cif_with_vesta_fix(text)?;
        let base = Cell {
            a: s.cell.a,
            b: s.cell.b,
            c: s.cell.c,
            alpha: s.cell.alpha,
            beta: s.cell.beta,
            gamma: s.cell.gamma,
        };
        let metric = base.reciprocal().context("invalid reciprocal lattice")?;
        let atoms = s
            .atoms
            .iter()
            .flat_map(|atom| {
                s.sites[atom.site]
                    .occupants
                    .iter()
                    .map(move |site| (atom, site))
            })
            .map(|(atom, site)| {
                let symbol = site.element.symbol();
                let factor = coefficients()
                    .get(if symbol == "D" { "H" } else { symbol })
                    .with_context(|| format!("no X-ray scattering factors for {symbol}"))?;
                ensure!(
                    site.occupancy.is_finite() && site.occupancy > 0.0 && site.b_iso.is_finite(),
                    "invalid occupancy or displacement parameter"
                );
                Ok((
                    Vector3::from_row_slice(&atom.position),
                    site.occupancy,
                    site.b_iso,
                    factor,
                ))
            })
            .collect::<Result<Vec<_>>>()?;
        ensure!(!atoms.is_empty(), "CIF contains no usable atoms");
        let mass_u = atoms.iter().map(|(_, occ, _, f)| occ * f.mass).sum();
        let [hmax, kmax, lmax] = [base.a, base.b, base.c].map(|edge| (edge / dmin).ceil() as i32);
        ensure!(
            hmax <= 160
                && kmax <= 160
                && lmax <= 160
                && i64::from(2 * hmax + 1) * i64::from(2 * kmax + 1) * i64::from(2 * lmax + 1)
                    <= 2_500_000,
            "CIF unit cell too large for requested angular range"
        );
        let mut lines = Vec::new();
        let max_q2 = dmin.recip().powi(2);
        for h in 0..=hmax {
            for k in -kmax..=kmax {
                for l in -lmax..=lmax {
                    if h == 0 && (k < 0 || (k == 0 && l <= 0)) {
                        continue;
                    }
                    let hkl = Vector3::new(h as f64, k as f64, l as f64);
                    let q2 = hkl.dot(&(metric * hkl));
                    if q2 > max_q2 || q2 < 0.00005 {
                        continue;
                    }
                    let s2 = q2 * 0.25;
                    let (mut re, mut im) = (0.0, 0.0);
                    for (position, occ, b, f) in &atoms {
                        let (s, c) = (std::f64::consts::TAU * hkl.dot(position)).sin_cos();
                        let value = occ * f.f0(s2) * (-b * s2).exp();
                        re += value * c;
                        im += value * s;
                    }
                    let intensity = 2.0 * (re * re + im * im);
                    if intensity > 1e-8 {
                        lines.push(Reflection { hkl, intensity });
                    }
                }
            }
        }
        ensure!(!lines.is_empty(), "no nonzero Bragg reflections");
        let max_i = lines.iter().map(|r| r.intensity).fold(0.0, f64::max);
        lines.retain(|r| r.intensity >= max_i * 1e-6);
        let mut diagnostics: Vec<_> = s.diagnostics.iter().map(|d| d.message.clone()).collect();
        let mut elements: Vec<_> = s
            .atoms
            .iter()
            .flat_map(|a| &s.sites[a.site].occupants)
            .map(|a| a.element.symbol().to_owned())
            .collect();
        elements.sort_unstable();
        elements.dedup();
        diagnostics.extend(normalization);
        Ok(Self {
            name: path
                .file_stem()
                .context("missing CIF name")?
                .to_string_lossy()
                .into(),
            path: path.to_owned(),
            space_group: s.space_group.hermann_mauguin.clone().unwrap_or_else(|| {
                s.space_group
                    .number
                    .map(|n| n.to_string())
                    .unwrap_or_else(|| "from CIF operations".into())
            }),
            base,
            elements,
            mass_u,
            lines,
            cell_groups: cell_groups(&s, base),
            diagnostics,
        })
    }
}

/// Retry only the known VESTA symmetry-token issue on a temporary copy.
/// Callers still apply their own block, symmetry and metric checks.
pub(crate) fn read_cif_with_vesta_fix(text: &str) -> Result<(Structure, Option<String>)> {
    let options = CifOptions::default();
    match cifmi::read_cif_str(text, &options) {
        Ok(structure) => Ok((structure, None)),
        Err(error) if error.to_string().contains("1/2t") => {
            let (normalized, count) = normalize_vesta_operations(text);
            if count == 0 {
                return Err(error.into());
            }
            let structure = cifmi::read_cif_str(&normalized, &options)?;
            let warning =
                format!("Normalized VESTA 1/2t → 1/2 in {count} symmetry operations in memory");
            Ok((structure, Some(warning)))
        }
        Err(error) => Err(error.into()),
    }
}

fn normalize_vesta_operations(text: &str) -> (String, usize) {
    let mut in_symmetry_loop = false;
    let mut changed = 0;
    let mut output = String::with_capacity(text.len());
    for line in text.lines() {
        let value = line.trim();
        if value == "loop_" || value.starts_with("data_") {
            in_symmetry_loop = false;
        } else if value.starts_with('_') {
            in_symmetry_loop = value.eq_ignore_ascii_case("_space_group_symop_operation_xyz");
        }
        let op = value.strip_prefix('\'').and_then(|v| v.strip_suffix('\''));
        if in_symmetry_loop
            && op.is_some_and(|v| {
                v.matches(',').count() == 2
                    && v.contains("1/2t")
                    && v.replace("1/2t", "1/2")
                        .chars()
                        .all(|c| "xyz0123456789+-,/ ".contains(c))
            })
        {
            output.push_str(&line.replace("1/2t", "1/2"));
            changed += 1;
        } else {
            output.push_str(line);
        }
        output.push('\n');
    }
    (output, changed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_display_name_does_not_make_different_structures_equivalent() {
        let phase = |intensity| Phase {
            name: "Same display name".into(),
            path: "phase.cif".into(),
            space_group: "P 1".into(),
            elements: vec!["C".into()],
            base: Cell {
                a: 5.,
                b: 5.,
                c: 5.,
                alpha: 90.,
                beta: 90.,
                gamma: 90.,
            },
            mass_u: 12.,
            lines: vec![Reflection {
                hkl: Vector3::new(1., 0., 0.),
                intensity,
            }],
            cell_groups: vec![vec![0, 1, 2]],
            diagnostics: vec![],
        };
        assert!(phase(1.).same_prototype(&phase(1.)));
        assert!(!phase(1.).same_prototype(&phase(2.)));
    }

    #[test]
    fn vesta_fix_is_limited_to_symmetry_loop() {
        let input = "data_test\nloop_\n_space_group_symop_operation_xyz\n  'x+1/2t, y+1/2t, z'\nloop_\n_note\n  'x+1/2t, y+1/2t, z'\n";
        let (out, count) = normalize_vesta_operations(input);
        assert_eq!(count, 1);
        assert!(out.contains("_space_group_symop_operation_xyz\n  'x+1/2, y+1/2, z'"));
        assert!(out.contains("_note\n  'x+1/2t, y+1/2t, z'"));
    }
}

#[cfg(test)]
mod adp_tests;

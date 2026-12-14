//! Conditional synthetic-only test of relative crystalline fractions.
//! No phase discovery, instrument correction, absolute or amorphous fraction,
//! covariance, or interpretation of diffraction observations is performed.
use anyhow::{Result, ensure};
use nalgebra::{DMatrix, linalg::SVD};

const MAX_PHASES: usize = 6;
const MAX_ROWS: usize = 250_000;
const MIN_SINGULAR_RATIO: f64 = 1e-6;
// Dimensionless numerical boundary guard in the weighted TRAINING model,
// not a physical detection/quantification threshold.
const MIN_RELATIVE_CONTRIBUTION: f64 = 1e-10;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScaleConvention {
    /// Each column is proportional to raw |F|². Convert with s * V * M_cell.
    RawStructureFactors,
    /// Each column was divided by M_cell². Convert with s * V / M_cell.
    CellMassSquaredNormalized,
}

pub struct PhaseColumn<'a> {
    /// Nonnegative, fixed structural template on the same row grid.
    pub values: &'a [f64],
    /// Mass of the unit cell in daltons, not formula weight or mass density.
    pub cell_mass_u: f64,
    pub cell_volume_a3: f64,
}

pub struct SyntheticMixture<'a> {
    pub convention: ScaleConvention,
    pub phases: &'a [PhaseColumn<'a>],
    pub intensity: &'a [f64],
    pub fixed_background: &'a [f64],
    /// Absolute per-row standard deviations, not variances or inverse weights.
    pub sigma: &'a [f64],
    pub held_out: &'a [bool],
}

#[derive(Debug)]
pub struct SyntheticFractionFit {
    pub convention: ScaleConvention,
    pub phase_scales: Vec<f64>,
    /// Percent of included crystalline components only, in phase input order.
    pub relative_weight_pct: Vec<f64>,
    pub training_condition: f64,
    pub train_rms_sigma: f64,
    pub held_out_rms_sigma: f64,
}

/// Small fixed-template NNLS validation helper. Tables with unsupported
/// rank/boundary do not return fractions; a small residual does not establish
/// that all required phases were included or the scale convention is correct.
pub fn fit_synthetic_mixture_v1(m: SyntheticMixture<'_>) -> Result<SyntheticFractionFit> {
    let n = m.intensity.len();
    let p = m.phases.len();
    ensure!(
        (2..=MAX_PHASES).contains(&p) && n <= MAX_ROWS,
        "XRD_QPA_SYNTHETIC_LIMIT"
    );
    ensure!(
        n == m.fixed_background.len()
            && n == m.sigma.len()
            && n == m.held_out.len()
            && m.phases.iter().all(|c| {
                c.values.len() == n
                    && c.cell_mass_u.is_normal()
                    && c.cell_mass_u > 0.
                    && c.cell_volume_a3.is_normal()
                    && c.cell_volume_a3 > 0.
                    && c.values.iter().all(|v| v.is_finite() && *v >= 0.)
            })
            && (0..n).all(|i| {
                m.intensity[i].is_finite()
                    && m.fixed_background[i].is_finite()
                    && m.fixed_background[i] >= 0.
                    && m.sigma[i].is_finite()
                    && m.sigma[i] > 0.
            }),
        "XRD_QPA_SYNTHETIC_INPUT"
    );

    let mut train = Vec::new();
    let mut held = Vec::new();
    for (i, &h) in m.held_out.iter().enumerate() {
        if h {
            held.push(i);
        } else {
            train.push(i);
        }
    }
    ensure!(
        train.len() >= p && held.len() >= 2,
        "XRD_QPA_SYNTHETIC_PARTITION"
    );

    let target: Vec<_> = (0..n)
        .map(|i| (m.intensity[i] - m.fixed_background[i]) / m.sigma[i])
        .collect();
    ensure!(
        target.iter().all(|v| v.is_finite()),
        "XRD_QPA_SYNTHETIC_NUMERIC"
    );
    let target_peak = train.iter().map(|&i| target[i].abs()).fold(0., f64::max);
    ensure!(target_peak.is_normal(), "XRD_QPA_SYNTHETIC_BOUNDARY");
    let train_y: Vec<_> = train.iter().map(|&i| target[i] / target_peak).collect();
    let train_y_norm = train_y.iter().map(|y| y * y).sum::<f64>().sqrt();

    let mut norms = Vec::with_capacity(p);
    let mut columns = Vec::with_capacity(p);
    for c in m.phases {
        let v: Vec<_> = train.iter().map(|&i| c.values[i] / m.sigma[i]).collect();
        ensure!(
            v.iter()
                .zip(&train)
                .all(|(&w, &i)| { w.is_finite() && (c.values[i] == 0. || w.is_normal()) }),
            "XRD_QPA_SYNTHETIC_NUMERIC"
        );
        let peak = v.iter().copied().fold(0., f64::max);
        ensure!(peak > 0., "XRD_QPA_SYNTHETIC_RANK");
        let norm = peak * v.iter().map(|w| (w / peak).powi(2)).sum::<f64>().sqrt();
        ensure!(norm.is_normal(), "XRD_QPA_SYNTHETIC_NUMERIC");
        norms.push(norm);
        columns.push(v.into_iter().map(|w| w / norm).collect::<Vec<_>>());
    }
    let train_a = DMatrix::from_fn(train.len(), p, |row, j| columns[j][row]);
    let svd = SVD::try_new(train_a, false, false, 1e-15, 1000)
        .ok_or_else(|| anyhow::anyhow!("XRD_QPA_SYNTHETIC_RANK"))?;
    let (lo, hi) = svd
        .singular_values
        .iter()
        .fold((f64::INFINITY, 0_f64), |(lo, hi), &v| {
            (lo.min(v), hi.max(v))
        });
    ensure!(
        hi.is_normal() && lo >= hi * MIN_SINGULAR_RATIO,
        "XRD_QPA_SYNTHETIC_RANK"
    );
    let a: Vec<_> = columns.iter().map(Vec::as_slice).collect();
    let solved = crate::least_squares::nonnegative(&a, &train_y)?;
    ensure!(
        solved
            .coefficients
            .iter()
            .all(|&c| c > train_y_norm * MIN_RELATIVE_CONTRIBUTION),
        "XRD_QPA_SYNTHETIC_BOUNDARY"
    );
    let phase_scales: Vec<_> = solved
        .coefficients
        .iter()
        .zip(norms)
        .map(|(c, norm)| (c / norm) * target_peak)
        .collect();
    ensure!(
        phase_scales.iter().all(|v| v.is_normal() && *v > 0.),
        "XRD_QPA_SYNTHETIC_NUMERIC"
    );

    let fold = |rows: &[usize]| -> Result<f64> {
        let residual: Vec<_> = rows
            .iter()
            .map(|&i| {
                let prediction: f64 = m
                    .phases
                    .iter()
                    .zip(&phase_scales)
                    .map(|(c, s)| c.values[i] * s)
                    .sum();
                prediction / m.sigma[i] - target[i]
            })
            .collect();
        ensure!(
            residual.iter().all(|r| r.is_finite()),
            "XRD_QPA_SYNTHETIC_NUMERIC"
        );
        let peak = residual.iter().map(|r| r.abs()).fold(0., f64::max);
        Ok(if peak == 0. {
            0.
        } else {
            peak * (residual.iter().map(|r| (r / peak).powi(2)).sum::<f64>() / (rows.len() as f64))
                .sqrt()
        })
    };
    let train_rms_sigma = fold(&train)?;
    let held_out_rms_sigma = fold(&held)?;
    // Work in relative log space to avoid intermediate overflow/underflow
    // of scale*cell volume*cell mass. Refuse unrepresentable fractions.
    let log_w: Vec<_> = phase_scales
        .iter()
        .zip(m.phases)
        .map(|(s, c)| {
            let mass = c.cell_mass_u.ln();
            s.ln()
                + c.cell_volume_a3.ln()
                + match m.convention {
                    ScaleConvention::RawStructureFactors => mass,
                    ScaleConvention::CellMassSquaredNormalized => -mass,
                }
        })
        .collect();
    let peak = log_w.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let w: Vec<_> = log_w.iter().map(|z| (z - peak).exp()).collect();
    let total = w.iter().sum::<f64>();
    let relative_weight_pct: Vec<_> = w.iter().map(|v| 100. * (v / total)).collect();
    ensure!(
        relative_weight_pct.iter().all(|v| v.is_normal() && *v > 0.),
        "XRD_QPA_SYNTHETIC_NUMERIC"
    );
    Ok(SyntheticFractionFit {
        convention: m.convention,
        phase_scales,
        relative_weight_pct,
        training_condition: hi / lo,
        train_rms_sigma,
        held_out_rms_sigma,
    })
}

pub struct StructuralMixture<'a> {
    pub phases: &'a [&'a crate::structure_input::BoundStructuralPhase],
    pub two_theta_deg: &'a [f64],
    pub intensity: &'a [f64],
    pub fixed_background: &'a [f64],
    pub sigma: &'a [f64],
    pub held_out: &'a [bool],
}

/// Synthetic scale test using only raw structural columns with bound mass.
/// A common exact grid and geometry do not certify experiment provenance,
/// the reflection range or a caller's cross-phase intensity corrections.
pub fn fit_synthetic_structural_mixture_v1(
    m: StructuralMixture<'_>,
) -> Result<SyntheticFractionFit> {
    ensure!(
        (2..=MAX_PHASES).contains(&m.phases.len()) && m.two_theta_deg.len() <= MAX_ROWS,
        "XRD_QPA_SYNTHETIC_LIMIT"
    );
    let grid = crate::structure_input::structural_grid_sha256(m.two_theta_deg);
    ensure!(
        m.phases.iter().all(|p| p.grid_sha256() == grid),
        "XRD_QPA_PHASE_GRID"
    );
    let g = m.phases[0].geometry_bits();
    ensure!(
        m.phases.iter().all(|p| p.geometry_bits() == g),
        "XRD_QPA_PHASE_GEOMETRY"
    );
    let phases = m
        .phases
        .iter()
        .map(|p| PhaseColumn {
            values: p.values(),
            cell_mass_u: p.cell_mass_u(),
            cell_volume_a3: p.cell_volume_a3(),
        })
        .collect::<Vec<_>>();
    fit_synthetic_mixture_v1(SyntheticMixture {
        convention: ScaleConvention::RawStructureFactors,
        phases: &phases,
        intensity: m.intensity,
        fixed_background: m.fixed_background,
        sigma: m.sigma,
        held_out: m.held_out,
    })
}

//! Bounded profile-only large solve. No global intensity-rank diagnostic.
//! An accepted numerical NNLS profile does not certify individual areas.
use super::{
    GroupArea, KKT, Metrics, NUMERIC, Request, TrainingSupport, column, emitted_kkt, identity,
    long_pawley, metrics, training_support, validate_with_dense_gate, weighted_column,
    weighted_datum,
};
use anyhow::{Result, ensure};

#[derive(Debug, serde::Serialize)]
pub struct LargeProfileReport {
    pub method: &'static str,
    pub request_sha256: String,
    /// Always false. Group areas are one feasible allocation, not isolated
    /// area estimates, even for an apparently exact curve.
    pub individual_areas_certified: bool,
    pub groups: Vec<GroupArea>,
    pub projected: Vec<f64>,
    pub fitted: Vec<f64>,
    pub residual: Vec<f64>,
    pub train: Metrics,
    pub held_out: Option<Metrics>,
    pub relative_kkt: f64,
    pub solves: usize,
    pub active_max: usize,
    pub work_units: u64,
}

/// All templates and their tails are evaluated on every input coordinate.
/// The existing bounded active-set solver does not silently trim columns.
/// Exceeding any budget fails without a report. Unlike the dense route this
/// makes no claim about rank, condition, correlations or joint holdout gain.
pub fn fit_large_profile_v1(q: Request<'_>) -> Result<LargeProfileReport> {
    let rows = validate_with_dense_gate(&q, false)?;
    let target: Vec<_> = rows
        .iter()
        .map(|&i| weighted_datum(q.intensity[i] - q.fixed_background[i], q.sigma[i]))
        .collect::<Result<_>>()?;
    let columns = q
        .groups
        .iter()
        .map(|g| column(g, q.x_deg))
        .collect::<Result<Vec<_>>>()?;
    let weighted = columns
        .iter()
        .map(|c| weighted_column(&q, &rows, c).map(|(values, _norm)| values))
        .collect::<Result<Vec<_>>>()?;
    let solved = long_pawley::solve(weighted, &target, || false)
        .map_err(|why| anyhow::anyhow!("XRD_PAWLEY_LARGE_SOLVE: {why}"))?;

    let mut projected = vec![0.; q.x_deg.len()];
    for (column, &area) in columns.iter().zip(&solved.areas) {
        ensure!(area.is_finite() && area >= 0., NUMERIC);
        for (total, &v) in projected.iter_mut().zip(column) {
            *total += area * v;
        }
    }
    let fitted: Vec<_> = projected
        .iter()
        .zip(q.fixed_background)
        .map(|(p, b)| p + b)
        .collect();
    let residual: Vec<_> = q
        .intensity
        .iter()
        .zip(&fitted)
        .map(|(y, f)| y - f)
        .collect();
    let emitted = emitted_kkt(&q, &rows, &target, &columns, &solved.areas, &residual)?;
    let relative_kkt = solved.relative_kkt.max(emitted);
    ensure!(relative_kkt <= KKT, "XRD_PAWLEY_EQ17_KKT");
    let train =
        metrics(&q, &residual, false)?.ok_or_else(|| anyhow::anyhow!("XRD_PAWLEY_EQ17_TRAIN"))?;
    let held_out = metrics(&q, &residual, true)?;
    let groups = q
        .groups
        .iter()
        .zip(&columns)
        .zip(&solved.areas)
        .map(|((group, column), &area)| GroupArea {
            id: group.id.clone(),
            centers_deg: group.lines.iter().map(|line| line.center_deg).collect(),
            area,
            training_support: if held_out.is_some() {
                training_support(&q, column)
            } else {
                TrainingSupport::Ratio(1.)
            },
        })
        .collect();
    Ok(LargeProfileReport {
        method: "large-fixed-physical-split-pv-pawley-v1",
        request_sha256: identity(&q),
        individual_areas_certified: false,
        groups,
        projected,
        fitted,
        residual,
        train,
        held_out,
        relative_kkt,
        solves: solved.solves,
        active_max: solved.active_max,
        work_units: solved.work,
    })
}

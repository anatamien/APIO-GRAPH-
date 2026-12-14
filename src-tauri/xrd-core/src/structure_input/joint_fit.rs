//! Experimental two-phase mono-line pilot with one symmetry-allowed atomic
//! offset and a uniform metric dilation per phase. No file writes or defaults.
use super::{
    CoordinateFitStatus, CoordinateParameter, ExplicitStructure, FixedProfileGeometry,
    FixedProfileRequest, SignedReflection, StructuralParameter, forward::project_candidate,
    typed_fit::ParameterEdits,
};
use crate::{
    least_squares::{SolverOptions, SolverResult, StopReason, minimize, nonnegative},
    parameters::ParameterSpec,
};
use anyhow::{Result, ensure};

const STARTS: [[f64; 3]; 3] = [[0.5, 0.5, 0.5], [0.25, 0.75, 0.25], [0.75, 0.25, 0.75]];
const MAX_TERMS: usize = 180_000_000;
const MAX_CALLS: usize = 600;

#[derive(Clone, Copy)]
pub struct JointPhase<'a> {
    pub source: &'a ExplicitStructure,
    pub source_sha256: &'a str,
    pub operation_sha256: &'a str,
    pub signed_reflections: &'a [SignedReflection],
    /// Uniform positive multiplier for all three edges; angles fixed.
    pub dilation_bounds: [f64; 2],
}

#[derive(Clone, Copy)]
pub struct JointCoordinate {
    pub phase: usize,
    pub parameter: CoordinateParameter,
}

pub struct JointStructureRequest<'a> {
    pub phases: [JointPhase<'a>; 2],
    pub two_theta_deg: &'a [f64],
    pub geometry: FixedProfileGeometry,
    pub intensity: &'a [f64],
    pub sigma: &'a [f64],
    pub fixed_background: &'a [f64],
    pub held_out: &'a [bool],
    pub coordinate: JointCoordinate,
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct JointStructureEstimate {
    pub dilation: [f64; 2],
    pub coordinate_offset: f64,
    pub scales: [f64; 2],
}

#[derive(Debug, serde::Serialize)]
pub struct JointStructureReport {
    pub status: CoordinateFitStatus,
    pub estimate: Option<JointStructureEstimate>,
    pub calculated: Option<Vec<f64>>,
    pub train_chi2: f64,
    pub holdout_chi2: f64,
    pub fixed_holdout_chi2: f64,
    pub at_numerical_floor: bool,
    pub projected_rank: usize,
    pub condition: Option<f64>,
    pub train_points: usize,
    pub held_points: usize,
    pub profile_calls: usize,
    pub solver_trials: Vec<StopReason>,
}

struct Trial {
    scales: [f64; 2],
    calculated: Vec<f64>,
    residual: Vec<f64>,
    separated_scales: bool,
}

struct Model<'a> {
    req: JointStructureRequest<'a>,
    edits: ParameterEdits,
    train: Vec<usize>,
    held: Vec<usize>,
    target: Vec<f64>,
    profile_calls: usize,
    terms_per_call: usize,
}
impl Model<'_> {
    fn evaluate(&mut self, values: &[f64]) -> Result<Trial> {
        self.profile_calls += 1;
        ensure!(
            self.profile_calls <= MAX_CALLS
                && self.profile_calls <= MAX_TERMS / self.terms_per_call,
            "XRD_JOINT_STRUCTURE_WORK_LIMIT"
        );
        let mut cols = Vec::with_capacity(2);
        for (i, p) in self.req.phases.iter().enumerate() {
            let edits = if i == self.req.coordinate.phase {
                self.edits.build(&values[2..3])
            } else {
                Vec::new()
            };
            let request = FixedProfileRequest {
                source_sha256: p.source_sha256,
                operation_sha256: p.operation_sha256,
                edits: &edits,
                two_theta_deg: self.req.two_theta_deg,
                geometry: self.req.geometry,
                signed_reflections: p.signed_reflections,
            };
            let mut candidate = p.source.prepare_profile(&request)?;
            // Uniform scaling preserves the imported metric's symmetry and
            // fractional special positions. Recompute q² and factors.
            candidate.cell.a *= values[i];
            candidate.cell.b *= values[i];
            candidate.cell.c *= values[i];
            cols.push(project_candidate(&request, &candidate)?);
        }
        let weighted: Vec<Vec<_>> = cols
            .iter()
            .map(|c| {
                self.train
                    .iter()
                    .map(|&i| c[i] / self.req.sigma[i])
                    .collect()
            })
            .collect();
        let solution = nonnegative(&[&weighted[0], &weighted[1]], &self.target)?;
        let scales = [solution.coefficients[0], solution.coefficients[1]];
        let norms: [f64; 2] =
            std::array::from_fn(|j| weighted[j].iter().fold(0.0_f64, |a, &v| a.hypot(v)));
        let scale_signal = [scales[0] * norms[0], scales[1] * norms[1]];
        let separated_scales = norms.iter().all(|v| v.is_finite() && *v > 0.)
            && scale_signal.iter().all(|v| v.is_finite() && *v >= 1.)
            && scale_signal[0].min(scale_signal[1]) >= 1e-8 * scale_signal[0].max(scale_signal[1])
            && weighted[0]
                .iter()
                .zip(&weighted[1])
                .map(|(a, b)| (a / norms[0]) * (b / norms[1]))
                .sum::<f64>()
                < 1. - 1e-10;
        let calculated: Vec<_> = self
            .req
            .fixed_background
            .iter()
            .enumerate()
            .map(|(i, b)| b + scales[0] * cols[0][i] + scales[1] * cols[1][i])
            .collect();
        let residual: Vec<_> = self
            .train
            .iter()
            .map(|&i| (self.req.intensity[i] - calculated[i]) / self.req.sigma[i])
            .collect();
        ensure!(
            calculated.iter().all(|v| v.is_finite()) && residual.iter().all(|v| v.is_finite()),
            "XRD_JOINT_STRUCTURE_NUMERIC"
        );
        Ok(Trial {
            scales,
            calculated,
            residual,
            separated_scales,
        })
    }
    fn holdout(&self, trial: &Trial) -> Result<f64> {
        let v = self
            .held
            .iter()
            .map(|&i| ((self.req.intensity[i] - trial.calculated[i]) / self.req.sigma[i]).powi(2))
            .sum::<f64>();
        ensure!(v.is_finite(), "XRD_JOINT_STRUCTURE_HOLDOUT_NUMERIC");
        Ok(v)
    }
}
/// Profiles nonnegative phase scales using training rows; held observations
/// affect only the final diagnostic score. This is not a phase-fraction export.
pub fn fit_joint_structure_v1(req: JointStructureRequest<'_>) -> Result<JointStructureReport> {
    let n = req.two_theta_deg.len();
    let sticks = req
        .phases
        .iter()
        .map(|p| p.signed_reflections.len())
        .sum::<usize>();
    ensure!(
        (20..=12000).contains(&n)
            && (2..=256).contains(&sticks)
            && req.phases.iter().all(|p| !p.signed_reflections.is_empty()),
        "XRD_JOINT_STRUCTURE_LIMIT"
    );
    ensure!(
        req.intensity.len() == n
            && req.sigma.len() == n
            && req.fixed_background.len() == n
            && req.held_out.len() == n
            && req.intensity.iter().all(|v| v.is_finite())
            && req.sigma.iter().all(|v| v.is_normal() && *v > 0.)
            && req
                .fixed_background
                .iter()
                .all(|v| v.is_finite() && *v >= 0.),
        "XRD_JOINT_STRUCTURE_INPUT"
    );
    ensure!(req.coordinate.phase < 2, "XRD_JOINT_STRUCTURE_PHASE");
    ensure!(
        req.phases.iter().all(|p| p.source.fixed_adp.is_empty()),
        "XRD_JOINT_STRUCTURE_ADP"
    );
    ensure!(
        req.phases[0].source.source_sha256() != req.phases[1].source.source_sha256(),
        "XRD_JOINT_STRUCTURE_DUPLICATE_PHASE"
    );
    let [a, b] = req.phases.map(|p| p.dilation_bounds);
    let par = req.coordinate.parameter;
    let limits = [a, b, [par.lower, par.upper]];
    let fixed = [1., 1., 0.];
    ensure!(
        limits
            .iter()
            .zip(fixed)
            .enumerate()
            .all(|(i, (&[lo, hi], x))| lo.is_finite()
                && hi.is_finite()
                && lo <= x
                && x <= hi
                && hi - lo >= 1e-4
                && (i == 2 || (0.98..=1.02).contains(&lo) && (0.98..=1.02).contains(&hi))),
        "XRD_JOINT_STRUCTURE_BOUNDS"
    );
    let (held, train): (Vec<_>, Vec<_>) = (0..n).partition(|&i| req.held_out[i]);
    ensure!(
        train.len() >= 16 && held.len() >= 4,
        "XRD_JOINT_STRUCTURE_SUPPORT"
    );
    let target = train
        .iter()
        .map(|&i| (req.intensity[i] - req.fixed_background[i]) / req.sigma[i])
        .collect();
    let edits = ParameterEdits::prepare(
        req.phases[req.coordinate.phase].source,
        &[StructuralParameter::Coordinate(par)],
    )?;
    let mut model = Model {
        req,
        edits,
        train,
        held,
        target,
        profile_calls: 0,
        terms_per_call: n * sticks,
    };
    let fixed_trial = model.evaluate(&fixed)?;
    let fixed_holdout_chi2 = model.holdout(&fixed_trial)?;
    let mut trials = Vec::with_capacity(STARTS.len());
    for start in STARTS {
        let specs: Vec<_> = limits
            .iter()
            .enumerate()
            .map(|(i, &[lo, hi])| ParameterSpec {
                id: ["phase/0/cell-scale", "phase/1/cell-scale", "site-offset"][i].into(),
                label: ["First cell scale", "Second cell scale", "Atomic offset"][i].into(),
                unit: "fractional".into(),
                value: lo + start[i] * (hi - lo),
                lower: lo,
                upper: hi,
                scale: hi - lo,
                refine: true,
            })
            .collect();
        trials.push(minimize(
            &specs,
            |v| Ok(model.evaluate(v)?.residual),
            SolverOptions {
                max_iterations: 40,
                objective_tolerance: 1e-11,
                ..Default::default()
            },
        )?);
    }
    let solver_trials = trials.iter().map(|q| q.stop).collect();
    trials.sort_by(|a, b| a.sse.total_cmp(&b.sse));
    let best = &trials[0];
    let best_eval = model.evaluate(&best.values)?;
    // Numerical-floor closure (weighted RMS <= 1e-8 sigma) gives nearly
    // the nonnegative objective's lower bound, even if LM declines another
    // step. Keep raw terminations visible and retain rank/bound/start gates.
    let numerical_floor = |q: &SolverResult| q.sse <= 1e-16 * model.train.len() as f64;
    let settled = |q: &SolverResult| {
        numerical_floor(q)
            || matches!(
                q.stop,
                StopReason::Gradient | StopReason::Step | StopReason::Objective
            )
    };
    let similar = |q: &SolverResult| q.sse <= best.sse + (1e-8 * best.sse).max(1e-7);
    let disagrees = |q: &SolverResult| {
        q.values
            .iter()
            .zip(&best.values)
            .zip(limits)
            .any(|((&v, &b), [lo, hi])| (v - b).abs() > 1e-4 * (hi - lo))
    };
    let status = if !best_eval.separated_scales
        || best.rank != 3
        || best.condition.is_none_or(|v| v > 1e6)
    {
        CoordinateFitStatus::NotSeparated
    } else if trials.iter().skip(1).any(|q| similar(q) && disagrees(q)) {
        CoordinateFitStatus::AlternativeMinima
    } else if !best.active_bounds.is_empty() {
        CoordinateFitStatus::ActiveBound
    } else if !settled(best)
        || trials
            .iter()
            .filter(|q| settled(q) && similar(q) && !disagrees(q))
            .count()
            < 2
    {
        CoordinateFitStatus::SolverStopped
    } else {
        CoordinateFitStatus::SupportedLocal
    };
    let holdout_chi2 = model.holdout(&best_eval)?;
    let accepted = status == CoordinateFitStatus::SupportedLocal;
    Ok(JointStructureReport {
        status,
        estimate: accepted.then(|| JointStructureEstimate {
            dilation: [best.values[0], best.values[1]],
            coordinate_offset: best.values[2],
            scales: best_eval.scales,
        }),
        calculated: accepted.then_some(best_eval.calculated),
        train_chi2: best.sse,
        holdout_chi2,
        fixed_holdout_chi2,
        at_numerical_floor: numerical_floor(best),
        projected_rank: best.rank,
        condition: best.condition,
        train_points: model.train.len(),
        held_points: model.held.len(),
        profile_calls: model.profile_calls,
        solver_trials,
    })
}

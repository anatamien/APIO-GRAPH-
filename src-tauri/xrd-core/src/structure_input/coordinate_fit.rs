use super::sensitivity::diagnose;
use super::typed_fit::ParameterEdits;
use super::{ExplicitStructure, FixedProfileRequest, Sensitivity, StructuralParameter};
use crate::least_squares::{SolverOptions, SolverResult, StopReason, minimize};
use crate::parameters::ParameterSpec;
use anyhow::{Result, ensure};
use std::cell::Cell;

const MAX_DIRECTIONS: usize = 3;
const MAX_PROFILE_CALLS: usize = 180;
const MAX_TOTAL_PROFILE_TERMS: usize = 320_000_000;
const MIN_PROJECTED_NORM: f64 = 1.;
const MAX_CONDITION: f64 = 1e6;
const STARTS: [f64; 3] = [0.2, 0.5, 0.8];

#[derive(Clone, Copy, Debug)]
pub struct CoordinateParameter {
    pub site: usize,
    /// Index in the deterministic fractional basis from site_motion().
    pub direction: usize,
    pub lower: f64,
    pub upper: f64,
}
pub struct FitRequest<'a, P> {
    /// Edits must be empty here: all candidate changes are explicit in parameters.
    pub profile: FixedProfileRequest<'a>,
    pub intensity: &'a [f64],
    pub fixed_background: &'a [f64],
    pub sigma: &'a [f64],
    pub held_out: &'a [bool],
    pub parameters: &'a [P],
}

pub type CoordinateFitRequest<'a> = FitRequest<'a, CoordinateParameter>;
pub type StructuralFitRequest<'a> = FitRequest<'a, StructuralParameter>;
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum CoordinateFitStatus {
    SupportedLocal,
    NotSeparated,
    AlternativeMinima,
    ActiveBound,
    SolverStopped,
}

#[derive(Debug, serde::Serialize)]
pub struct CoordinateFitReport {
    pub status: CoordinateFitStatus,
    pub projected_rank: usize,
    /// Present only for a locally supported result, in request order.
    pub offsets: Option<Vec<f64>>,
    pub scale: f64,
    pub train_chi2: f64,
    pub holdout_chi2: f64,
    pub training_points: usize,
    pub held_out_points: usize,
    pub solver_stop: StopReason,
    pub solver_trials: Vec<StopReason>,
    pub sensitivity: Option<Sensitivity>,
    pub sensitivity_stable: bool,
    pub profile_evaluations: usize,
}

struct Model<'a> {
    source: &'a ExplicitStructure,
    request: StructuralFitRequest<'a>,
    targets: ParameterEdits,
    train: Vec<usize>,
    held: Vec<usize>,
    weighted_observed: Vec<f64>,
    calls: Cell<usize>,
    terms: usize,
}

impl ExplicitStructure {
    /// Experimental local fit for selected symmetry-allowed coordinate
    /// offsets. Cell, profile, background and occupancies stay fixed. Only
    /// the scale is profiled out, using training points. Held-out scores are diagnostic only. No uncertainty,
    /// global uniqueness, or independent experimental validation is implied.
    pub fn fit_coordinates_v1(
        &self,
        request: CoordinateFitRequest<'_>,
    ) -> Result<CoordinateFitReport> {
        ensure!(
            (1..=MAX_DIRECTIONS).contains(&request.parameters.len()),
            "XRD_COORDINATE_PARAMETER_SCOPE"
        );
        let parameters = request
            .parameters
            .iter()
            .copied()
            .map(StructuralParameter::Coordinate)
            .collect::<Vec<_>>();
        let FitRequest {
            profile,
            intensity,
            fixed_background,
            sigma,
            held_out,
            ..
        } = request;
        self.fit_structure_v1(FitRequest {
            profile,
            intensity,
            fixed_background,
            sigma,
            held_out,
            parameters: &parameters,
        })
    }

    /// The guarded local fit with typed coordinate, two-species occupancy
    /// transfer and isotropic B offsets. No common occupancy multiplier.
    pub fn fit_structure_v1(
        &self,
        request: StructuralFitRequest<'_>,
    ) -> Result<CoordinateFitReport> {
        let model = Model::new(self, request)?;
        let params = model.request.parameters;
        let mut trials = Vec::with_capacity(STARTS.len());
        for start in 0..STARTS.len() {
            let specs = params
                .iter()
                .enumerate()
                .map(|(i, p)| {
                    let [lower, upper] = p.limits();
                    ParameterSpec {
                        id: format!("structure-parameter-{i}"),
                        label: format!("{p:?}"),
                        unit: p.unit().into(),
                        value: lower + STARTS[(start + i) % STARTS.len()] * p.span(),
                        lower,
                        upper,
                        scale: p.span(),
                        refine: true,
                    }
                })
                .collect::<Vec<_>>();
            trials.push(minimize(
                &specs,
                |values| {
                    let scaled = model.profile(values)?;
                    let scale = model.train_scale(&scaled)?;
                    Ok(model.residual(&scaled, scale, &model.train))
                },
                SolverOptions {
                    max_iterations: 40,
                    objective_tolerance: 1e-8,
                    ..SolverOptions::default()
                },
            )?);
        }
        let solver_trials = trials.iter().map(|t| t.stop).collect();
        trials.sort_by(|a, b| a.sse.total_cmp(&b.sse));
        let min_sse = trials[0].sse;
        // Prefer a genuinely stopped solution over a stalled run only at
        // numerically equivalent training error. The raw stops are retained.
        let chosen = trials
            .iter()
            .position(|t| {
                usable_stop(t.stop)
                    && t.active_bounds.is_empty()
                    && t.sse - min_sse <= 1e-8 * min_sse.max(1.)
            })
            .unwrap_or(0);
        let best = &trials[chosen];
        let signal = model.profile(&best.values)?;
        let scale = model.train_scale(&signal)?;
        let (sensitivity, coarse) = if scale > 0. {
            (
                Some(model.sensitivity(&best.values, &signal, scale, 0.5)?),
                Some(model.sensitivity(&best.values, &signal, scale, 1.)?),
            )
        } else {
            (None, None)
        };
        let projected_rank = sensitivity.as_ref().map_or(0, |s| s.rank);
        let sensitivity_stable =
            sensitivity
                .as_ref()
                .zip(coarse.as_ref())
                .is_some_and(|(fine, coarse)| {
                    fine.rank == coarse.rank
                        && fine.independent == coarse.independent
                        && fine
                            .projected_norms
                            .iter()
                            .zip(&coarse.projected_norms)
                            .all(|(&a, &b)| (a - b).abs() <= 1e-3 * a.max(b).max(1.))
                });
        let enough = |s: &Sensitivity| {
            s.rank == params.len()
                && best.rank == params.len()
                && s.condition.is_some_and(|c| {
                    let max_column = s.projected_norms.iter().copied().fold(0., f64::max);
                    c <= MAX_CONDITION && max_column / c >= MIN_PROJECTED_NORM
                })
                && s.independent.iter().all(|&v| v)
                && s.projected_norms.iter().all(|&n| n >= MIN_PROJECTED_NORM)
        };
        let separated = sensitivity_stable
            && sensitivity.as_ref().is_some_and(enough)
            && coarse.as_ref().is_some_and(enough);
        // Similar training scores at substantially different offsets are
        // grounds for caution. This is a fixed screening heuristic, not a
        // confidence interval or a proof that all minima were searched.
        let alternative = trials
            .iter()
            .enumerate()
            .any(|(i, other)| i != chosen && similar_candidate(best, other, params));
        let status = if !separated {
            CoordinateFitStatus::NotSeparated
        } else if alternative {
            CoordinateFitStatus::AlternativeMinima
        } else if !best.active_bounds.is_empty() {
            CoordinateFitStatus::ActiveBound
        } else if usable_stop(best.stop) {
            CoordinateFitStatus::SupportedLocal
        } else {
            CoordinateFitStatus::SolverStopped
        };
        let train_chi2 = chi2(&model.residual(&signal, scale, &model.train))?;
        let holdout_chi2 = chi2(&model.residual(&signal, scale, &model.held))?;
        Ok(CoordinateFitReport {
            status,
            projected_rank,
            offsets: (status == CoordinateFitStatus::SupportedLocal).then(|| best.values.clone()),
            scale,
            train_chi2,
            holdout_chi2,
            training_points: model.train.len(),
            held_out_points: model.held.len(),
            solver_stop: best.stop,
            solver_trials,
            sensitivity,
            sensitivity_stable,
            profile_evaluations: model.calls.get(),
        })
    }
}

impl<'a> Model<'a> {
    fn new(source: &'a ExplicitStructure, request: StructuralFitRequest<'a>) -> Result<Self> {
        let n = request.profile.two_theta_deg.len();
        ensure!(
            (10..=crate::MAX_POINTS).contains(&n)
                && [
                    request.intensity.len(),
                    request.fixed_background.len(),
                    request.sigma.len(),
                    request.held_out.len()
                ]
                .iter()
                .all(|&m| m == n),
            "XRD_COORDINATE_ARRAY_SHAPE"
        );
        ensure!(
            request.profile.edits.is_empty()
                && (1..=MAX_DIRECTIONS).contains(&request.parameters.len()),
            "XRD_COORDINATE_PARAMETER_SCOPE"
        );
        let terms = n
            .checked_mul(request.profile.signed_reflections.len())
            .filter(|&v| v > 0 && v <= 8_000_000)
            .ok_or_else(|| anyhow::anyhow!("XRD_COORDINATE_WORK_LIMIT"))?;
        let targets = ParameterEdits::prepare(source, request.parameters)?;
        let mut train = Vec::new();
        let mut held = Vec::new();
        let mut weighted_observed = Vec::with_capacity(n);
        for i in 0..n {
            let (y, b, s) = (
                request.intensity[i],
                request.fixed_background[i],
                request.sigma[i],
            );
            ensure!(
                y.is_finite() && b.is_finite() && b >= 0. && s.is_finite() && s > 0.,
                "XRD_COORDINATE_OBSERVATION: row {i}"
            );
            let wy = (y - b) / s;
            ensure!(wy.is_finite(), "XRD_COORDINATE_OBSERVATION: row {i}");
            weighted_observed.push(wy);
            if request.held_out[i] {
                held.push(i);
            } else {
                train.push(i);
            }
        }
        ensure!(
            train.len() >= 8 && held.len() >= 2 && train[0] == 0 && train.last() == Some(&(n - 1)),
            "XRD_COORDINATE_HOLDOUT"
        );
        Ok(Self {
            source,
            request,
            targets,
            train,
            held,
            weighted_observed,
            calls: Cell::new(0),
            terms,
        })
    }

    fn profile(&self, values: &[f64]) -> Result<Vec<f64>> {
        let calls = self.calls.get() + 1;
        ensure!(
            calls <= MAX_PROFILE_CALLS && calls * self.terms <= MAX_TOTAL_PROFILE_TERMS,
            "XRD_COORDINATE_WORK_LIMIT"
        );
        self.calls.set(calls);
        let edits = self.targets.build(values);
        let p = &self.request.profile;
        let mut shape = self.source.evaluate_profile(FixedProfileRequest {
            source_sha256: p.source_sha256,
            operation_sha256: p.operation_sha256,
            edits: &edits,
            two_theta_deg: p.two_theta_deg,
            geometry: p.geometry,
            signed_reflections: p.signed_reflections,
        })?;
        for (x, &s) in shape.iter_mut().zip(self.request.sigma) {
            *x /= s;
            ensure!(x.is_finite(), "XRD_COORDINATE_PROFILE");
        }
        Ok(shape)
    }
    fn train_scale(&self, shape: &[f64]) -> Result<f64> {
        // One nonnegative least-squares column. Normalize before forming
        // dot products; only training points can influence this scale.
        let peak = self.train.iter().map(|&i| shape[i]).fold(0., f64::max);
        ensure!(
            peak > 0. && peak.is_finite(),
            "XRD_COORDINATE_NO_PROFILE_SIGNAL"
        );
        let (num, den) = self.train.iter().fold((0., 0.), |(num, den), &i| {
            let c = shape[i] / peak;
            (c.mul_add(self.weighted_observed[i], num), c.mul_add(c, den))
        });
        let scale = (num / den).max(0.) / peak;
        ensure!(num.is_finite() && scale.is_finite(), "XRD_COORDINATE_SCALE");
        Ok(scale)
    }
    fn residual(&self, shape: &[f64], scale: f64, rows: &[usize]) -> Vec<f64> {
        rows.iter()
            .map(|&i| scale.mul_add(shape[i], -self.weighted_observed[i]))
            .collect()
    }
    fn sensitivity(
        &self,
        values: &[f64],
        shape: &[f64],
        scale: f64,
        step_ratio: f64,
    ) -> Result<Sensitivity> {
        let scale_col = self
            .train
            .iter()
            .map(|&i| scale * shape[i])
            .collect::<Vec<_>>();
        let mut derivatives = Vec::with_capacity(values.len());
        for (j, p) in self.request.parameters.iter().enumerate() {
            let h = step_ratio * (p.span() * 1e-3).min(p.max_derivative_step());
            let [lower, upper] = p.limits();
            let mut lo = values.to_vec();
            let mut hi = values.to_vec();
            lo[j] = (values[j] - h).max(lower);
            hi[j] = (values[j] + h).min(upper);
            let a = self.profile(&lo)?;
            let b = self.profile(&hi)?;
            // Change in whitened intensity per full span of the named
            // coordinate, with the current positive fitted scale held fixed.
            let multiplier = scale * p.span() / (hi[j] - lo[j]);
            derivatives.push(
                self.train
                    .iter()
                    .map(|&i| multiplier * (b[i] - a[i]))
                    .collect::<Vec<_>>(),
            );
        }
        let columns = derivatives.iter().map(Vec::as_slice).collect::<Vec<_>>();
        diagnose(&scale_col, &columns)
    }
}

fn similar_candidate(a: &SolverResult, b: &SolverResult, params: &[StructuralParameter]) -> bool {
    (b.sse - a.sse).abs() <= 1.
        && a.values
            .iter()
            .zip(&b.values)
            .zip(params)
            .any(|((x, y), p)| (x - y).abs() > 0.05 * p.span())
}

fn chi2(r: &[f64]) -> Result<f64> {
    let s = r.iter().map(|v| v * v).sum::<f64>();
    ensure!(s.is_finite(), "XRD_COORDINATE_RESIDUAL");
    Ok(s)
}

fn usable_stop(stop: StopReason) -> bool {
    matches!(
        stop,
        StopReason::Gradient | StopReason::Objective | StopReason::Step
    )
}

use super::{
    FULL_STEPS, Fit, Grid, NOTICEABLE_WEIGHT_SHIFT_PP, Options, Phase, ReflectionCheck, Scan,
    check_reflections, refine, weights,
};
use anyhow::Result;
use serde::Serialize;

#[derive(Serialize)]
pub struct CompositionCheck {
    pub tested_models: Vec<BackgroundFit>,
    pub phases: Vec<PhaseCheck>,
}

#[derive(Serialize)]
pub struct BackgroundFit {
    pub knot_step_deg: f64,
    pub rwp_pct: f64,
    pub weights_pct: Vec<f64>,
    pub anchor_flexibility: Option<f64>,
}

#[derive(Serialize)]
pub struct PhaseCheck {
    pub name: String,
    pub weight_pct: f64,
    pub weight_sigma_pp: Option<f64>,
    pub background_range_pct: [f64; 2],
    pub nearby_model_range_pct: [f64; 2],
    pub sensitive: bool,
    pub supported_windows: usize,
    pub tested_windows: usize,
    #[serde(flatten)]
    pub reflections: ReflectionCheck,
}

pub fn run(scan: &Scan, phases: &[Phase], opt: Options, fit: &Fit) -> Result<CompositionCheck> {
    crate::background::require_independent_background(
        scan.background_anchors.as_ref(),
        opt.anchored_background,
    )?;
    let fine = (opt.background * 0.8).max(2.0);
    let mut tested_models = vec![BackgroundFit {
        knot_step_deg: opt.background,
        rwp_pct: fit.rwp,
        weights_pct: fit.phases.iter().map(|p| p.weight_pct).collect(),
        anchor_flexibility: opt.anchored_background.then_some(opt.background_flex),
    }];
    if fine < opt.background {
        let fine_opt = Options {
            background: if opt.anchored_background {
                opt.background
            } else {
                fine
            },
            background_flex: if opt.anchored_background {
                opt.background_flex * 0.8
            } else {
                opt.background_flex
            },
            ..opt
        };
        let grid = Grid::new(scan, fine_opt, 1)?;
        let model = refine(
            &grid,
            scan,
            phases,
            fit.model.clone(),
            fine_opt,
            FULL_STEPS,
            4,
        );
        tested_models.insert(
            0,
            BackgroundFit {
                knot_step_deg: fine_opt.background,
                rwp_pct: grid.data_rwp(&super::curves(&grid, scan, phases, &model, fine_opt).0),
                weights_pct: weights(phases, &model),
                anchor_flexibility: opt.anchored_background.then_some(fine_opt.background_flex),
            },
        );
    }
    tested_models.push(BackgroundFit {
        knot_step_deg: if opt.anchored_background {
            opt.background
        } else {
            opt.background * 1.45
        },
        rwp_pct: fit.background_check_rwp,
        weights_pct: fit.background_check_weights_pct.clone(),
        anchor_flexibility: opt
            .anchored_background
            .then_some(opt.background_flex * 1.25),
    });
    let mixture: Vec<_> = fit.model.parts.iter().map(|c| c.phase).collect();
    let checks = fit
        .phases
        .iter()
        .zip(&mixture)
        .enumerate()
        .map(|(index, (phase, &id))| {
            let background_range_pct = tested_models
                .iter()
                .map(|f| f.weights_pct[index])
                .fold([phase.weight_pct; 2], |[lo, hi], w| [lo.min(w), hi.max(w)]);
            let nearby = phase.weight_nearby_fit_range_pct;
            let sensitive = unstable(background_range_pct)
                || unstable(nearby)
                || (fit.composition_sensitive && mixture.len() > 1);
            let reflections = check_reflections(scan, phases, opt, &mixture, id)?;
            let supported_windows = reflections
                .windows
                .iter()
                .filter(|w| {
                    w.training_weight_pct > 0.0
                        && w.sse_improvement_pct > 0.0
                        && w.peak_shape_ratio.is_some_and(|r| r > 0.0)
                })
                .count();
            Ok(PhaseCheck {
                name: phase.name.clone(),
                weight_pct: phase.weight_pct,
                weight_sigma_pp: phase.weight_sigma_pp,
                background_range_pct,
                nearby_model_range_pct: nearby,
                sensitive,
                supported_windows,
                tested_windows: reflections.windows.len(),
                reflections,
            })
        })
        .collect::<Result<_>>()?;
    Ok(CompositionCheck {
        tested_models,
        phases: checks,
    })
}

fn unstable([lo, hi]: [f64; 2]) -> bool {
    hi - lo > NOTICEABLE_WEIGHT_SHIFT_PP || (lo == 0.0 && hi > 0.0)
}

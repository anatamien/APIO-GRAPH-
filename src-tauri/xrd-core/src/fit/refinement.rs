use super::*;
use crate::least_squares::{SolverOptions, minimize, nonnegative};
use crate::parameters::{ParameterRegistry, ParameterSpec};
use crate::refinement::{RefinedParameter, RefinementRecipe, RefinementReport};

#[derive(Clone)]
enum Binding {
    Cell(usize, usize, f64, bool),
    Width(usize, usize),
    Texture(usize, usize),
    Zero,
    Asymmetry,
}

fn descriptors(
    phases: &[Phase],
    ids: &[String],
    opt: Options,
) -> (Vec<ParameterSpec>, Vec<Binding>) {
    let mut specs = Vec::new();
    let mut bindings = Vec::new();
    let names = ["a", "b", "c", "alpha", "beta", "gamma"];
    for (i, phase) in phases.iter().enumerate() {
        let base = phase.base.values();
        for (k, group) in phase.cell_groups.iter().enumerate() {
            let first = group[0];
            let length = first < 3;
            let value = base[first];
            let span = if length { value * opt.cell_range } else { 7. };
            let name = group
                .iter()
                .map(|&j| names[j])
                .collect::<Vec<_>>()
                .join("=");
            specs.push(ParameterSpec {
                id: format!("phase/{}/cell/{name}", ids[i]),
                label: format!("{} · {name}", phase.name),
                unit: if length { "Å" } else { "°" }.into(),
                value,
                lower: value - span,
                upper: value + span,
                scale: if length { value * 0.01 } else { 1. },
                refine: span > 0.,
            });
            bindings.push(Binding::Cell(i, k, value, length));
        }
        let groups = phase.cell_groups.len();
        for (suffix, k) in [("width", groups), ("width-001", groups + 1)] {
            if suffix == "width-001" && !uses_layered_profile(phase, opt) {
                continue;
            }
            specs.push(ParameterSpec {
                id: format!("phase/{}/{suffix}", ids[i]),
                label: format!("{} · {suffix}", phase.name),
                unit: "°".into(),
                value: 0.42,
                lower: crate::profile::MIN_SPECIMEN_WIDTH_DEG,
                upper: 7.,
                scale: 0.2,
                refine: true,
            });
            bindings.push(Binding::Width(i, k));
        }
        if uses_layered_profile(phase, opt) {
            specs.push(ParameterSpec {
                id: format!("phase/{}/texture", ids[i]),
                label: format!("{} · texture", phase.name),
                unit: "1".into(),
                value: 1.,
                lower: (-0.46_f64).exp(),
                upper: 0.46_f64.exp(),
                scale: 0.1,
                refine: true,
            });
            bindings.push(Binding::Texture(i, groups + 2));
        }
    }
    specs.push(ParameterSpec {
        id: "global/zero".into(),
        label: "2θ zero".into(),
        unit: "°".into(),
        value: 0.,
        lower: -opt.zero_range,
        upper: opt.zero_range,
        scale: 0.05,
        refine: opt.zero_range > 0.,
    });
    bindings.push(Binding::Zero);
    if opt.profile_model == Some(crate::profile::ProfileModel::SplitVoigt) {
        specs.push(ParameterSpec {
            id: "global/asymmetry".into(),
            label: "Right / left half-width".into(),
            unit: "1".into(),
            value: 1.,
            lower: 0.25,
            upper: 4.,
            scale: 0.1,
            refine: true,
        });
        bindings.push(Binding::Asymmetry);
    }
    (specs, bindings)
}
pub fn specs(phases: &[Phase], ids: &[String], opt: Options) -> Vec<ParameterSpec> {
    descriptors(phases, ids, opt).0
}

fn values(model: &Model, bindings: &[Binding]) -> Vec<f64> {
    bindings
        .iter()
        .map(|b| match *b {
            Binding::Cell(i, k, base, true) => base * (1. + model.parts[i].p[k]),
            Binding::Cell(i, k, base, false) => base + model.parts[i].p[k],
            Binding::Width(i, k) | Binding::Texture(i, k) => model.parts[i].p[k].exp(),
            Binding::Zero => model.zero,
            Binding::Asymmetry => model.asymmetry,
        })
        .collect()
}
fn apply(model: &Model, bindings: &[Binding], values: &[f64]) -> Model {
    let mut m = model.clone();
    for (binding, &value) in bindings.iter().zip(values) {
        match *binding {
            Binding::Cell(i, k, base, true) => m.parts[i].p[k] = value / base - 1.,
            Binding::Cell(i, k, base, false) => m.parts[i].p[k] = value - base,
            Binding::Width(i, k) | Binding::Texture(i, k) => m.parts[i].p[k] = value.ln(),
            Binding::Zero => m.zero = value,
            Binding::Asymmetry => m.asymmetry = value,
        }
    }
    m
}
struct CachedTemplate {
    asymmetry: f64,
    parameters: Vec<f64>,
    zero: f64,
    template: Template,
}
struct ProfileEvaluator<'a> {
    grid: &'a Grid,
    scan: &'a Scan,
    phases: &'a [Phase],
    opt: Options,
    cache: Vec<Option<CachedTemplate>>,
}
impl<'a> ProfileEvaluator<'a> {
    fn new(grid: &'a Grid, scan: &'a Scan, phases: &'a [Phase], opt: Options) -> Self {
        Self {
            grid,
            scan,
            phases,
            opt,
            cache: std::iter::repeat_with(|| None).take(phases.len()).collect(),
        }
    }
    fn project(&mut self, mut model: Model) -> Result<(Model, Vec<f64>)> {
        ensure!(
            model
                .parts
                .iter()
                .all(|p| self.phases[p.phase].cell(&p.p).reciprocal().is_some()),
            "XRD_CELL_INVALID"
        );
        for part in &model.parts {
            let entry = &mut self.cache[part.phase];
            if entry.as_ref().is_none_or(|cached| {
                cached.parameters != part.p
                    || cached.zero != model.zero
                    || cached.asymmetry.to_bits() != model.asymmetry.to_bits()
            }) {
                *entry = Some(CachedTemplate {
                    asymmetry: model.asymmetry,
                    parameters: part.p.clone(),
                    zero: model.zero,
                    template: template(
                        self.grid,
                        self.scan,
                        self.phases,
                        part,
                        model.zero,
                        self.opt,
                        model.asymmetry,
                    ),
                });
            }
        }
        let templates: Vec<_> = model
            .parts
            .iter()
            .map(|p| &self.cache[p.phase].as_ref().unwrap().template)
            .collect();
        let columns: Vec<_> = templates.iter().map(|t| t.projection.as_slice()).collect();
        let linear = nonnegative(&columns, &self.grid.yp)?;
        model.scales = linear.coefficients;
        model.sse = linear.sse;
        let residual = projected_residual(self.grid, &templates, &model.scales);
        Ok((model, residual))
    }
}

#[derive(Clone, Copy)]
pub struct RefinementInput<'a> {
    pub recipe: &'a RefinementRecipe,
    pub ids: &'a [String],
    pub masked: bool,
}

pub(super) fn refine_model(
    grid: &Grid,
    scan: &Scan,
    phases: &[Phase],
    model: Model,
    opt: Options,
    input: RefinementInput<'_>,
) -> Result<(Model, RefinementReport)> {
    let recipe = input.recipe;
    let ids = input.ids;
    recipe.validate_version()?;
    ensure!(
        model.parts.iter().enumerate().all(|(i, p)| p.phase == i)
            && model.parts.len() == phases.len(),
        "XRD_REFINEMENT_PHASE_ORDER"
    );
    let (specs, bindings) = descriptors(phases, ids, opt);
    let registry = ParameterRegistry::new(specs, &recipe.overrides, &recipe.links)?;
    let seed = values(&model, &bindings);
    let mut parameters = registry.independent().to_vec();
    for p in &mut parameters {
        if !recipe
            .overrides
            .iter()
            .any(|o| o.id == p.id && o.value.is_some())
        {
            let at = registry.specs().iter().position(|v| v.id == p.id).unwrap();
            p.value = seed[at].clamp(p.lower, p.upper);
        }
    }
    let mut evaluator = ProfileEvaluator::new(grid, scan, phases, opt);
    let result = minimize(
        &parameters,
        |free| {
            let full = registry.resolve(free)?;
            evaluator
                .project(apply(&model, &bindings, &full))
                .map(|(_, r)| r)
        },
        SolverOptions::default(),
    )?;
    let full = registry.resolve(&result.values)?;
    let (mut model, _) = evaluator.project(apply(&model, &bindings, &full))?;
    model.score = grid.score(
        model.sse,
        parameters.len() + model.scales.iter().filter(|&&s| s > 0.).count(),
    );
    let observation_sse = curves(grid, scan, phases, &model, opt)
        .0
        .iter()
        .zip(&grid.y)
        .zip(&grid.sw)
        .map(|((c, y), w)| ((y - c) * w).powi(2))
        .sum();
    let report = RefinementReport {
        version: 1,
        algorithm: "bounded-lm-v1",
        warm_start: if opt.profile_model == Some(crate::profile::ProfileModel::FcjVoigt) {
            "fcj-voigt-pattern-search-v1"
        } else if opt.profile_model == Some(crate::profile::ProfileModel::SplitVoigt) {
            "split-voigt-pattern-search-v1"
        } else if opt.profile_model.is_some() {
            "voigt-pattern-search-v1"
        } else if input.masked {
            "masked-pattern-search-v1"
        } else {
            "apio-xrd-1"
        },
        stop: result.stop,
        iterations: result.iterations,
        evaluations: result.evaluations,
        independent_ids: parameters.iter().map(|p| p.id.clone()).collect(),
        parameters: registry
            .specs()
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let free = parameters.iter().any(|v| v.id == p.id);
                RefinedParameter {
                    spec: ParameterSpec {
                        value: full[i],
                        ..p.clone()
                    },
                    state: if registry.linked(i) {
                        "linked"
                    } else if free {
                        "refined"
                    } else {
                        "fixed"
                    },
                    at_bound: free
                        && ((full[i] - p.lower).abs() <= 1e-7 * p.scale + 1e-12
                            || (full[i] - p.upper).abs() <= 1e-7 * p.scale + 1e-12),
                }
            })
            .collect(),
        objective_sse: model.sse,
        observation_sse,
        rank: result.rank,
        condition: result.condition,
        correlations: result.correlations,
    };
    Ok((model, report))
}

#[cfg(test)]
mod cache_tests {
    use super::*;
    #[test]
    fn cached_projection_invalidates_for_width_and_zero_changes() {
        let x: Vec<_> = (0..201).map(|i| 10. + i as f64 * 0.1).collect();
        let theta = (1.5406_f64 / 10.).asin();
        let width = 0.5 / theta.cos();
        let center = 2. * theta.to_degrees() + 0.05;
        let y = x
            .iter()
            .map(|x| {
                let z = (x - center) / width;
                20. + if z.abs() <= 8. {
                    5. / width
                        * (0.55
                            * (4. * std::f64::consts::LN_2 / std::f64::consts::PI).sqrt()
                            * (-4. * std::f64::consts::LN_2 * z * z).exp()
                            + 0.45 * 2. / std::f64::consts::PI / (1. + 4. * z * z))
                } else {
                    0.
                }
            })
            .collect();
        let scan = Scan {
            bank: None,
            x,
            y,
            weights: vec![1.; 201],
            radiation: crate::scan::Radiation {
                wavelengths_a: vec![1.5406],
                relative_intensity: vec![1.],
                source: "synthetic".into(),
            },
            meta: Default::default(),
            background_anchors: None,
            fixed_background: Some(vec![20.; 201]),
        };
        let opt = Options {
            profile_model: None,
            fcj_geometry: None,
            max_phases: 1,
            beam: 1,
            min_angle: 10.,
            max_angle: 30.,
            background: 3.,
            anchored_background: false,
            background_flex: 0.,
            cell_range: 0.04,
            zero_range: 0.15,
            layered: false,
            instrument: None,
        };
        let phase = Phase {
            name: "single synthetic reflection".into(),
            path: "synthetic.cif".into(),
            space_group: "P m -3 m".into(),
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
            lines: vec![crate::crystal::Reflection {
                hkl: nalgebra::Vector3::new(1., 0., 0.),
                intensity: 1.,
            }],
            cell_groups: vec![vec![0, 1, 2]],
            diagnostics: vec![],
        };
        let phases = vec![phase];
        let grid = Grid::new(&scan, opt, 1).unwrap();
        let mut cache = ProfileEvaluator::new(&grid, &scan, &phases, opt);
        let mut model = Model {
            asymmetry: 1.,
            parts: vec![Component {
                phase: 0,
                p: vec![0., 0.2_f64.ln()],
            }],
            zero: 0.,
            scales: vec![1.],
            score: 0.,
            sse: 0.,
        };
        assert!(cache.project(model.clone()).unwrap().0.sse > 1.);
        model.zero = 0.05;
        assert!(cache.project(model.clone()).unwrap().0.sse > 1.);
        model.parts[0].p[1] = 0.5_f64.ln();
        assert!(cache.project(model.clone()).unwrap().0.sse < 1e-14);
        model.zero = 0.;
        assert!(cache.project(model).unwrap().0.sse > 0.1);
    }
}

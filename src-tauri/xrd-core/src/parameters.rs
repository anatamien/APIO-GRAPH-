//! Physical parameters and exact, dimensionally checked affine constraints.
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

pub const MAX_PARAMETERS: usize = 64;

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ParameterSpec {
    pub id: String,
    pub label: String,
    pub unit: String,
    pub value: f64,
    pub lower: f64,
    pub upper: f64,
    pub scale: f64,
    pub refine: bool,
}
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ParameterOverride {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lower: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub upper: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refine: Option<bool>,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ParameterLink {
    pub target: String,
    pub source: String,
    pub factor: f64,
    pub offset: f64,
}

pub struct ParameterRegistry {
    specs: Vec<ParameterSpec>,
    independent: Vec<ParameterSpec>,
    free: Vec<usize>,
    // Each parameter = factor * root + offset; roots may be fixed.
    affine: Vec<(usize, f64, f64)>,
    linked: Vec<bool>,
}
impl ParameterRegistry {
    pub fn new(
        mut specs: Vec<ParameterSpec>,
        overrides: &[ParameterOverride],
        links: &[ParameterLink],
    ) -> Result<Self> {
        ensure!(
            specs.len() <= MAX_PARAMETERS
                && overrides.len() <= specs.len()
                && links.len() <= specs.len(),
            "XRD_PARAMETERS_LIMIT"
        );
        let mut ids = HashMap::new();
        for (i, p) in specs.iter().enumerate() {
            ensure!(
                !p.id.is_empty()
                    && p.id.len() <= 256
                    && p.label.chars().count() <= 600
                    && p.unit.len() <= 32
                    && ids.insert(p.id.clone(), i).is_none(),
                "XRD_PARAMETER_ID"
            );
            check(p)?;
        }
        let mut seen = HashSet::new();
        for o in overrides {
            let &i = ids
                .get(&o.id)
                .ok_or_else(|| anyhow::anyhow!("XRD_PARAMETER_UNKNOWN: {}", o.id))?;
            ensure!(seen.insert(i), "XRD_PARAMETER_DUPLICATE");
            let p = &mut specs[i];
            if let Some(v) = o.lower {
                ensure!(v >= p.lower, "XRD_PARAMETER_BOUNDS");
                p.lower = v;
            }
            if let Some(v) = o.upper {
                ensure!(v <= p.upper, "XRD_PARAMETER_BOUNDS");
                p.upper = v;
            }
            if let Some(v) = o.value {
                p.value = v;
            }
            if let Some(v) = o.refine {
                p.refine = v;
            }
            check_limits(p)?;
            if !links.iter().any(|link| link.target == p.id) {
                check(p)?;
            }
        }
        let mut edges = vec![None; specs.len()];
        for link in links {
            let (&target, &source) = (
                ids.get(&link.target)
                    .ok_or_else(|| anyhow::anyhow!("XRD_PARAMETER_UNKNOWN"))?,
                ids.get(&link.source)
                    .ok_or_else(|| anyhow::anyhow!("XRD_PARAMETER_UNKNOWN"))?,
            );
            ensure!(
                target != source && edges[target].is_none(),
                "XRD_PARAMETER_LINK"
            );
            ensure!(
                specs[target].unit == specs[source].unit
                    && link.factor.is_finite()
                    && link.offset.is_finite(),
                "XRD_PARAMETER_LINK_UNIT"
            );
            ensure!(
                !overrides
                    .iter()
                    .any(|o| o.id == link.target && (o.value.is_some() || o.refine.is_some())),
                "XRD_PARAMETER_LINK_OVERRIDE"
            );
            edges[target] = Some((source, link.factor, link.offset));
        }
        fn flatten(
            i: usize,
            edges: &[Option<(usize, f64, f64)>],
            marks: &mut [u8],
            affine: &mut [(usize, f64, f64)],
        ) -> Result<()> {
            ensure!(marks[i] != 1, "XRD_PARAMETER_CYCLE");
            if marks[i] == 2 {
                return Ok(());
            }
            marks[i] = 1;
            affine[i] = if let Some((j, a, b)) = edges[i] {
                flatten(j, edges, marks, affine)?;
                let (root, c, d) = affine[j];
                let factor = a * c;
                let offset = a * d + b;
                ensure!(
                    factor.is_finite() && offset.is_finite(),
                    "XRD_PARAMETER_LINK_OVERFLOW"
                );
                (root, factor, offset)
            } else {
                (i, 1., 0.)
            };
            marks[i] = 2;
            Ok(())
        }
        let mut affine = vec![(0, 0., 0.); specs.len()];
        let mut marks = vec![0; specs.len()];
        for i in 0..specs.len() {
            flatten(i, &edges, &mut marks, &mut affine)?;
        }
        let mut bounds: Vec<_> = specs.iter().map(|p| (p.lower, p.upper)).collect();
        for (i, &(root, a, b)) in affine.iter().enumerate() {
            let p = &specs[i];
            if a == 0. {
                ensure!(b >= p.lower && b <= p.upper, "XRD_PARAMETER_BOUNDS");
            } else {
                let lo = (p.lower - b) / a;
                let hi = (p.upper - b) / a;
                ensure!(
                    lo.is_finite() && hi.is_finite(),
                    "XRD_PARAMETER_LINK_OVERFLOW"
                );
                bounds[root].0 = bounds[root].0.max(lo.min(hi));
                bounds[root].1 = bounds[root].1.min(lo.max(hi));
            }
        }
        let mut free = Vec::new();
        let mut independent = Vec::new();
        for i in 0..specs.len() {
            if edges[i].is_none() {
                specs[i].lower = bounds[i].0;
                specs[i].upper = bounds[i].1;
                check(&specs[i])?;
                if specs[i].refine && specs[i].lower < specs[i].upper {
                    free.push(i);
                    independent.push(specs[i].clone());
                }
            }
        }
        let registry = Self {
            specs,
            independent,
            free,
            affine,
            linked: edges.iter().map(Option::is_some).collect(),
        };
        registry.resolve(
            &registry
                .independent
                .iter()
                .map(|p| p.value)
                .collect::<Vec<_>>(),
        )?;
        Ok(registry)
    }
    pub fn independent(&self) -> &[ParameterSpec] {
        &self.independent
    }
    pub fn specs(&self) -> &[ParameterSpec] {
        &self.specs
    }
    pub fn linked(&self, index: usize) -> bool {
        self.linked[index]
    }
    pub fn resolve(&self, values: &[f64]) -> Result<Vec<f64>> {
        ensure!(values.len() == self.free.len(), "XRD_PARAMETER_DIMENSION");
        let mut roots: Vec<_> = self.specs.iter().map(|p| p.value).collect();
        for (&i, &v) in self.free.iter().zip(values) {
            ensure!(
                v.is_finite() && v >= self.specs[i].lower && v <= self.specs[i].upper,
                "XRD_PARAMETER_BOUNDS"
            );
            roots[i] = v;
        }
        self.affine
            .iter()
            .enumerate()
            .map(|(i, &(root, a, b))| {
                let value = a * roots[root] + b;
                let p = &self.specs[i];
                let tolerance = 1e-12 * (1. + p.lower.abs().max(p.upper.abs()));
                ensure!(
                    value.is_finite()
                        && value >= p.lower - tolerance
                        && value <= p.upper + tolerance,
                    "XRD_PARAMETER_BOUNDS"
                );
                Ok(value)
            })
            .collect()
    }
}
fn check(p: &ParameterSpec) -> Result<()> {
    check_limits(p)?;
    ensure!(
        p.value >= p.lower && p.value <= p.upper,
        "XRD_PARAMETER_BOUNDS: {}",
        p.id
    );
    Ok(())
}
fn check_limits(p: &ParameterSpec) -> Result<()> {
    ensure!(
        [p.value, p.lower, p.upper, p.scale]
            .iter()
            .all(|v| v.is_finite())
            && p.scale > 0.
            && p.lower <= p.upper,
        "XRD_PARAMETER_BOUNDS: {}",
        p.id
    );
    Ok(())
}

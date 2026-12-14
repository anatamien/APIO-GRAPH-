use crate::{
    least_squares::StopReason,
    parameters::{ParameterLink, ParameterOverride, ParameterSpec},
};
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct RefinementRecipe {
    pub version: u32,
    pub algorithm: String,
    #[serde(default)]
    pub overrides: Vec<ParameterOverride>,
    #[serde(default)]
    pub links: Vec<ParameterLink>,
}
impl Default for RefinementRecipe {
    fn default() -> Self {
        Self {
            version: 1,
            algorithm: "bounded-lm-v1".into(),
            overrides: Vec::new(),
            links: Vec::new(),
        }
    }
}
impl RefinementRecipe {
    pub fn validate_version(&self) -> Result<()> {
        ensure!(
            self.version == 1 && self.algorithm == "bounded-lm-v1",
            "XRD_RECIPE_VERSION"
        );
        Ok(())
    }
}
#[derive(Clone, Serialize)]
pub struct RefinedParameter {
    #[serde(flatten)]
    pub spec: ParameterSpec,
    pub state: &'static str,
    pub at_bound: bool,
}
#[derive(Clone, Serialize)]
pub struct RefinementReport {
    pub version: u32,
    pub algorithm: &'static str,
    pub warm_start: &'static str,
    pub stop: StopReason,
    pub iterations: usize,
    pub evaluations: usize,
    pub independent_ids: Vec<String>,
    pub parameters: Vec<RefinedParameter>,
    pub objective_sse: f64,
    pub observation_sse: f64,
    pub rank: usize,
    pub condition: Option<f64>,
    pub correlations: Option<Vec<Vec<f64>>>,
}

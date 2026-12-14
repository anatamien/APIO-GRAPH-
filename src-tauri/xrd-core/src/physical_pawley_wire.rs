//! Opt-in worker transport for explicit physical template columns.
//! No archive, CIF or default template selection is part of this action.
use crate::{
    decomposition::physical_pawley::{self, Group, JointHoldoutGain, LargeProfileReport, Report},
    wire,
};
use anyhow::{Result, ensure};
use serde::{Deserialize, Deserializer, Serialize, de};

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    version: u32,
    joint_holdout_gain: bool,
    #[serde(
        deserialize_with = "strict_floats",
        serialize_with = "wire::write_floats"
    )]
    x_deg: Vec<f64>,
    #[serde(
        deserialize_with = "strict_floats",
        serialize_with = "wire::write_floats"
    )]
    intensity: Vec<f64>,
    #[serde(
        deserialize_with = "strict_floats",
        serialize_with = "wire::write_floats"
    )]
    sigma: Vec<f64>,
    #[serde(
        deserialize_with = "strict_floats",
        serialize_with = "wire::write_floats"
    )]
    fixed_background: Vec<f64>,
    held_out: Vec<bool>,
    groups: Vec<Group>,
}

#[derive(Serialize)]
pub(crate) struct Response {
    version: u32,
    fit: Report,
    joint_holdout_gain: Gain,
}

#[derive(Serialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
enum Gain {
    NotRequested,
    NotEvaluated,
    NoHoldout,
    Ratio(f64),
    Unrepresentable,
}

pub(crate) fn calculate(r: Request) -> Result<Response> {
    ensure!(r.version == 1, "XRD_PAWLEY_WIRE_VERSION");
    let q = r.borrowed();
    let (fit, joint_holdout_gain) = if r.joint_holdout_gain {
        let (fit, gain) = physical_pawley::fit_with_joint_holdout_gain_v1(q)?;
        (
            fit,
            match gain {
                JointHoldoutGain::NoHoldout => Gain::NoHoldout,
                JointHoldoutGain::Ratio(ratio) => Gain::Ratio(ratio),
                JointHoldoutGain::Unrepresentable => Gain::Unrepresentable,
            },
        )
    } else {
        (physical_pawley::fit_v1(q)?, Gain::NotRequested)
    };
    Ok(Response {
        version: 1,
        fit,
        joint_holdout_gain,
    })
}

impl Request {
    fn borrowed(&self) -> physical_pawley::Request<'_> {
        physical_pawley::Request {
            x_deg: &self.x_deg,
            intensity: &self.intensity,
            sigma: &self.sigma,
            fixed_background: &self.fixed_background,
            held_out: &self.held_out,
            groups: &self.groups,
        }
    }
}

#[derive(Serialize)]
pub(crate) struct LargeResponse {
    version: u32,
    fit: LargeProfileReport,
    joint_holdout_gain: Gain,
}

pub(crate) fn calculate_large(r: Request) -> Result<LargeResponse> {
    ensure!(r.version == 1, "XRD_PAWLEY_WIRE_VERSION");
    ensure!(!r.joint_holdout_gain, "XRD_PAWLEY_LARGE_GAIN_UNAVAILABLE");
    Ok(LargeResponse {
        version: 1,
        fit: physical_pawley::fit_large_profile_v1(r.borrowed())?,
        joint_holdout_gain: Gain::NotEvaluated,
    })
}
// Only decimal strings cross the request boundary. This preserves exact
// binary64 identity across the Tauri parse/serialize step and the worker.
fn decimal<E: de::Error>(text: &str) -> Result<f64, E> {
    if text.len() > 350 {
        return Err(E::custom("XRD_PAWLEY_WIRE_FLOAT"));
    }
    text.parse::<f64>()
        .ok()
        .filter(|value| value.is_finite())
        .ok_or_else(|| E::custom("XRD_PAWLEY_WIRE_FLOAT"))
}

pub(crate) fn strict_float<'de, D: Deserializer<'de>>(d: D) -> Result<f64, D::Error> {
    decimal(&String::deserialize(d)?)
}

fn strict_floats<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<f64>, D::Error> {
    Vec::<String>::deserialize(d)?
        .iter()
        .map(|text| decimal(text))
        .collect()
}

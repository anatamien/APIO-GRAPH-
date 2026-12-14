//! Engines 3/4 observation transport uses decimal strings through both IPC hops.
//! This avoids the legacy JSON float parser's one-ULP rounding without changing
//! historical engine 1/2 requests. Scientific arrays remain f64 inside the core.
use crate::{FitRequest, Settings};
use serde::{
    Deserialize, Deserializer, Serialize, Serializer,
    ser::{SerializeSeq, SerializeStruct},
};

#[derive(Deserialize)]
#[serde(untagged)]
enum Float {
    Number(f64),
    Decimal(String),
}
impl Float {
    fn value<E: serde::de::Error>(self) -> Result<f64, E> {
        let value = match self {
            Self::Number(v) => v,
            Self::Decimal(s) => s.parse::<f64>().map_err(E::custom)?,
        };
        if value.is_finite() {
            Ok(value)
        } else {
            Err(E::custom("nonfinite observation or interval"))
        }
    }
}
pub fn float<'de, D: Deserializer<'de>>(d: D) -> Result<f64, D::Error> {
    Float::deserialize(d)?.value()
}
pub fn write_float<S: Serializer>(value: &f64, s: S) -> Result<S::Ok, S::Error> {
    s.collect_str(value)
}
pub fn optional_float<'de, D: Deserializer<'de>>(d: D) -> Result<Option<f64>, D::Error> {
    Option::<Float>::deserialize(d)?
        .map(Float::value)
        .transpose()
}
pub fn pair<'de, D: Deserializer<'de>>(d: D) -> Result<[f64; 2], D::Error> {
    let [a, b] = <[Float; 2]>::deserialize(d)?;
    Ok([a.value()?, b.value()?])
}
pub fn write_pair<S: Serializer>(value: &[f64; 2], s: S) -> Result<S::Ok, S::Error> {
    [Decimal(value[0]), Decimal(value[1])].serialize(s)
}
pub fn write_floats<S: Serializer>(values: &[f64], s: S) -> Result<S::Ok, S::Error> {
    PreciseSlice(values).serialize(s)
}
pub fn triple<'de, D: Deserializer<'de>>(d: D) -> Result<[f64; 3], D::Error> {
    let [a, b, c] = <[Float; 3]>::deserialize(d)?;
    Ok([a.value()?, b.value()?, c.value()?])
}
pub fn floats<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<f64>, D::Error> {
    Vec::<Float>::deserialize(d)?
        .into_iter()
        .map(Float::value)
        .collect()
}
pub fn optional_floats<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Vec<f64>>, D::Error> {
    Option::<Vec<Float>>::deserialize(d)?
        .map(|values| values.into_iter().map(Float::value).collect())
        .transpose()
}
pub fn ranges<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<[f64; 2]>, D::Error> {
    Vec::<[Float; 2]>::deserialize(d)?
        .into_iter()
        .map(|[a, b]| Ok([a.value()?, b.value()?]))
        .collect()
}

struct Decimal(f64);
impl Serialize for Decimal {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(&self.0)
    }
}
struct PreciseSlice<'a>(&'a [f64]);
impl Serialize for PreciseSlice<'_> {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut seq = s.serialize_seq(Some(self.0.len()))?;
        for &v in self.0 {
            seq.serialize_element(&Decimal(v))?;
        }
        seq.end()
    }
}
pub fn write_ranges<S: Serializer>(ranges: &[[f64; 2]], s: S) -> Result<S::Ok, S::Error> {
    let mut seq = s.serialize_seq(Some(ranges.len()))?;
    for &[a, b] in ranges {
        seq.serialize_element(&[Decimal(a), Decimal(b)])?;
    }
    seq.end()
}
struct PreciseDomain<'a>(&'a Settings);
impl Serialize for PreciseDomain<'_> {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut value = serde_json::to_value(self.0).map_err(serde::ser::Error::custom)?;
        value["min_angle"] = serde_json::Value::String(self.0.min_angle.to_string());
        value["max_angle"] = serde_json::Value::String(self.0.max_angle.to_string());
        // Keep the legacy primary exactly equal to the first explicit line.
        if self.0.radiation_lines.is_some() {
            value["wavelength"] = serde_json::Value::String(self.0.wavelength.to_string());
        }
        value.serialize(s)
    }
}
impl Serialize for FitRequest {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let precise =
            !self.settings.excluded_ranges.is_empty() || self.settings.profile_model.is_some();
        let mut out =
            s.serialize_struct("FitRequest", if self.refinement.is_some() { 6 } else { 5 })?;
        if precise {
            out.serialize_field("x", &PreciseSlice(&self.x))?;
            out.serialize_field("y", &PreciseSlice(&self.y))?;
            out.serialize_field("weights", &self.weights.as_deref().map(PreciseSlice))?;
        } else {
            out.serialize_field("x", &self.x)?;
            out.serialize_field("y", &self.y)?;
            out.serialize_field("weights", &self.weights)?;
        }
        out.serialize_field("phases", &self.phases)?;
        if precise {
            out.serialize_field("settings", &PreciseDomain(&self.settings))?
        } else {
            out.serialize_field("settings", &self.settings)?
        }
        if let Some(recipe) = &self.refinement {
            out.serialize_field("refinement", recipe)?;
        }
        out.end()
    }
}

use anyhow::{Context, Result, bail, ensure};
use roxmltree::Document;
use serde::Serialize;
use std::{
    collections::BTreeMap,
    fs::File,
    io::{Cursor, Read, Seek},
    path::Path,
};
use zip::ZipArchive;

#[derive(Debug, Clone, Serialize)]
pub struct Radiation {
    pub wavelengths_a: Vec<f64>,
    pub relative_intensity: Vec<f64>,
    pub source: String,
}

impl Radiation {
    fn doublet(first: f64, second: Option<f64>, ratio: f64, source: &str) -> Result<Self> {
        ensure!((0.1..=5.0).contains(&first), "invalid wavelength {first}");
        ensure!(ratio.is_finite() && ratio >= 0.0, "invalid Kα2/Kα1 ratio");
        let mut wavelengths = vec![first];
        let mut weights = vec![1.0];
        if let Some(second) = second.filter(|s| *s > 0.0 && ratio > 0.0) {
            ensure!((0.1..=5.0).contains(&second), "invalid wavelength {second}");
            wavelengths.push(second);
            weights = vec![1.0 / (1.0 + ratio), ratio / (1.0 + ratio)];
        }
        Ok(Self {
            wavelengths_a: wavelengths,
            relative_intensity: weights,
            source: source.to_owned(),
        })
    }
}

#[derive(Debug, Clone)]
pub struct Scan {
    pub bank: Option<u32>,
    pub x: Vec<f64>,
    pub y: Vec<f64>,
    pub weights: Vec<f64>,
    pub radiation: Radiation,
    pub meta: BTreeMap<String, String>,
    pub background_anchors: Option<crate::background::AnchorSet>,
    pub fixed_background: Option<Vec<f64>>,
}

#[derive(Clone, Copy)]
pub struct ReadOptions {
    pub wavelength: Option<f64>,
    pub wavelength2: Option<f64>,
    pub ratio: Option<f64>,
}

fn number(s: &str) -> Option<f64> {
    let n = s.trim().replace(',', ".").parse::<f64>().ok()?;
    n.is_finite().then_some(n)
}

fn decode(b: &[u8]) -> Result<String> {
    if b.starts_with(&[0xff, 0xfe]) || b.starts_with(&[0xfe, 0xff]) {
        ensure!(b.len() % 2 == 0, "truncated UTF-16");
        let little_endian = b[0] == 0xff;
        let chars: Vec<_> = b[2..]
            .chunks_exact(2)
            .map(|c| {
                if little_endian {
                    u16::from_le_bytes([c[0], c[1]])
                } else {
                    u16::from_be_bytes([c[0], c[1]])
                }
            })
            .collect();
        return String::from_utf16(&chars).context("bad UTF-16");
    }
    Ok(String::from_utf8_lossy(b)
        .trim_start_matches('\u{feff}')
        .to_string())
}

fn columns(line: &str) -> Vec<&str> {
    let mut parts: Vec<_> = line
        .split(|c: char| c.is_whitespace() || c == ';')
        .filter(|p| !p.is_empty())
        .collect();
    if parts.len() == 1 && line.matches(',').count() == 1 {
        parts = line.trim().split(',').collect();
    }
    parts
}

fn checked_profile(text: &str, rasx: bool) -> Result<(Vec<f64>, Vec<f64>, Vec<f64>)> {
    let mut x = Vec::new();
    let mut y = Vec::new();
    let mut weights = Vec::new();
    let mut ended = false;
    for (i, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with("//") {
            continue;
        }
        let parts = columns(line);
        let values = match parts.as_slice() {
            [a, b] if !rasx => number(a).zip(number(b)).map(|(x, y)| (x, y, 1.0)),
            [a, b, c] if rasx => number(a)
                .zip(number(b))
                .zip(number(c))
                .map(|((x, y), k)| (x, y, k)),
            _ => None,
        };
        let Some((angle, count, attenuation)) = values else {
            if rasx {
                bail!("invalid RASX profile row {}", i + 1);
            }
            ended |= !x.is_empty();
            continue;
        };
        ensure!(!ended, "multiple numeric sections in TXT at line {}", i + 1);
        ensure!(
            (0.0..180.0).contains(&angle) && count >= 0.0 && attenuation > 0.0,
            "invalid 2θ, count or attenuation at line {}",
            i + 1
        );
        ensure!(
            x.last().is_none_or(|previous| *previous < angle),
            "2θ must be increasing at line {}",
            i + 1
        );
        x.push(angle);
        y.push(count * attenuation);
        weights.push(1.0 / (count.max(1.0) * attenuation * attenuation));
    }
    ensure!(
        x.len() >= 40 && x[x.len() - 1] - x[0] >= 1.0 && y.iter().any(|v| *v > 0.0),
        "no usable continuous 2θ/intensity profile"
    );
    ensure!(
        y.iter().all(|v| v.is_finite()) && weights.iter().all(|v| v.is_finite() && *v > 0.0),
        "profile intensity or weights exceed numeric range"
    );
    Ok((x, y, weights))
}

fn radiation(
    opts: ReadOptions,
    fields: &BTreeMap<String, String>,
    rasx: bool,
) -> Result<Radiation> {
    let get = |keys: &[&str]| {
        keys.iter()
            .find_map(|k| fields.get(*k).and_then(|s| number(s)))
    };
    if let Some(first) = opts.wavelength {
        return Radiation::doublet(
            first,
            opts.wavelength2,
            opts.ratio.unwrap_or(0.497),
            "CLI override",
        );
    }
    let wave_type = fields
        .get("WaveType")
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    let beta = matches!(wave_type.as_str(), "kb" | "kbeta" | "kβ");
    if beta {
        let kb = get(&["WavelengthKbeta"]).context("Kβ scan without WavelengthKbeta")?;
        return Radiation::doublet(kb, None, 0.0, "RASX Kβ");
    }
    if rasx {
        ensure!(
            matches!(
                wave_type.as_str(),
                "" | "ka" | "ka1" | "kalpha" | "kalpha1" | "kα" | "kα1"
            ),
            "unsupported RASX wave type {wave_type:?}; use --wavelength to override"
        );
    }
    let first = get(&["WavelengthKalpha1", "lambda1"]);
    let explicit_mono = matches!(wave_type.as_str(), "ka1" | "kalpha1" | "kα1");
    let second = get(&["WavelengthKalpha2", "lambda2"]);
    let ratio = opts
        .ratio
        .or_else(|| get(&["IntensityRatioKalpha2", "Kalpha2Kalpha1Ratio", "r"]));
    match first {
        Some(first) => {
            let second = if explicit_mono {
                None
            } else {
                opts.wavelength2.or(second)
            };
            let source = if rasx { "RASX header" } else { "TXT header" };
            let source = if second.is_some() && ratio.is_none() {
                format!("{source}; Kα2/Kα1=0.497 assumed")
            } else {
                source.to_owned()
            };
            Radiation::doublet(first, second, ratio.unwrap_or(0.497), &source)
        }
        None => bail!("no wavelength in scan header; provide an explicit wavelength"),
    }
}

pub(crate) fn archive_text<R: Read + Seek>(z: &mut ZipArchive<R>, name: &str) -> Result<String> {
    let mut f = z
        .by_name(name)
        .with_context(|| format!("archive member {name}"))?;
    ensure!(
        f.size() <= 32 * 1024 * 1024,
        "archive member {name} exceeds 32 MiB"
    );
    let mut buf = Vec::new();
    (&mut f).take(32 * 1024 * 1024 + 1).read_to_end(&mut buf)?;
    ensure!(
        buf.len() <= 32 * 1024 * 1024,
        "archive member {name} exceeds 32 MiB"
    );
    decode(&buf)
}

fn read_rasx<R: Read + Seek>(reader: R, opts: ReadOptions) -> Result<Vec<Scan>> {
    let mut zip = ZipArchive::new(reader)?;
    let mut members: Vec<_> = zip
        .file_names()
        .filter_map(|name| {
            let (dir, file) = name.split_once('/')?;
            let bank = dir.strip_prefix("Data")?.parse::<u32>().ok()?;
            let profile = file
                .strip_prefix("Profile")?
                .strip_suffix(".txt")?
                .parse::<u32>()
                .ok()?;
            Some((bank, profile, name.to_owned()))
        })
        .collect();
    members.sort();
    ensure!(!members.is_empty(), "no RASX DataN/ProfileM.txt");
    members
        .into_iter()
        .map(|(bank, profile, name)| {
            let condition = format!("Data{bank}/MesurementConditions{profile}.xml");
            let xml = archive_text(&mut zip, &condition).or_else(|_| {
                archive_text(
                    &mut zip,
                    &format!("Data{bank}/MeasurementConditions{profile}.xml"),
                )
            })?;
            let doc = Document::parse(&xml).context("malformed RASX conditions XML")?;
            let mut meta = BTreeMap::new();
            for node in doc
                .descendants()
                .filter(|n| n.is_element() && !n.children().any(|c| c.is_element()))
            {
                let tag = node.tag_name().name();
                if matches!(
                    tag,
                    "AxisName"
                        | "TargetName"
                        | "WaveType"
                        | "Current"
                        | "CurrentUnit"
                        | "Voltage"
                        | "VoltageUnit"
                        | "WavelengthKalpha1"
                        | "WavelengthKalpha2"
                        | "WavelengthKbeta"
                        | "IntensityRatioKalpha2"
                        | "Kalpha2Kalpha1Ratio"
                        | "Step"
                        | "PositionUnit"
                        | "IntensityUnit"
                        | "Speed"
                        | "SpeedUnit"
                        | "Mode"
                        | "SystemName"
                        | "FocusSize"
                        | "PixelSize"
                        | "DataCount"
                ) {
                    if let Some(text) = node.text() {
                        meta.entry(tag.to_owned())
                            .or_insert_with(|| text.trim().to_owned());
                    }
                }
            }
            if let Some(hw) = doc
                .descendants()
                .find(|n| n.has_tag_name("HWConfigurations"))
            {
                for node in hw.descendants().filter(|n| n.is_element()) {
                    if node.has_tag_name("Category") {
                        if let Some((category, unit)) =
                            node.attribute("Name").zip(node.attribute("SelectedUnit"))
                        {
                            meta.insert(format!("Hardware/{category}"), unit.to_string());
                        }
                    } else if node.has_tag_name("Distance") {
                        if let Some(((from, to), value)) = node
                            .attribute("From")
                            .zip(node.attribute("To"))
                            .zip(node.attribute("Value"))
                        {
                            let unit = node.attribute("Unit").unwrap_or("");
                            meta.insert(
                                format!("Hardware/Distance/{from}/{to}"),
                                format!("{value} {unit}").trim().to_owned(),
                            );
                        }
                    } else if node.has_tag_name("Optics") {
                        if let Some(attribute) = node
                            .children()
                            .find(|n| n.has_tag_name("Attribute"))
                            .and_then(|n| n.text())
                        {
                            meta.insert("Hardware/Optics".into(), attribute.into());
                        }
                    }
                }
            }
            let axis = meta.get("AxisName").context("no RASX scan axis")?;
            let normalized = axis.to_ascii_lowercase().replace([' ', '/', '_', '-'], "");
            ensure!(
                matches!(
                    normalized.as_str(),
                    "twotheta" | "twothetatheta" | "twothetaomega"
                ),
                "RASX scan axis {axis:?} is not a powder 2θ scan"
            );
            if let Some(unit) = meta.get("PositionUnit") {
                ensure!(
                    matches!(
                        unit.to_ascii_lowercase().as_str(),
                        "deg" | "degree" | "degrees" | "°"
                    ),
                    "unsupported scan unit {unit}"
                );
            }
            meta.insert("ProfileMember".into(), name.clone());
            let rad = radiation(opts, &meta, true)?;
            let (x, y, weights) = checked_profile(&archive_text(&mut zip, &name)?, true)?;
            Ok(Scan {
                fixed_background: None,
                background_anchors: None,
                bank: Some(bank),
                x,
                y,
                weights,
                radiation: rad,
                meta,
            })
        })
        .collect()
}

pub fn read(path: &Path, opts: ReadOptions) -> Result<Vec<Scan>> {
    if path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("rasx"))
    {
        return read_rasx(File::open(path)?, opts);
    }
    read_text(&decode(&std::fs::read(path)?)?, opts)
}

pub fn read_bytes(name: &str, bytes: &[u8], opts: ReadOptions) -> Result<Vec<Scan>> {
    if name.to_ascii_lowercase().ends_with(".rasx") {
        return read_rasx(Cursor::new(bytes), opts);
    }
    read_text(&decode(bytes)?, opts)
}

fn read_text(text: &str, opts: ReadOptions) -> Result<Vec<Scan>> {
    let mut meta = BTreeMap::new();
    for line in text.lines() {
        if let Some((key, value)) = line.split_once('=') {
            let key = key.trim().to_ascii_lowercase();
            if matches!(key.as_str(), "lambda1" | "lambda2" | "r") {
                meta.insert(key, value.trim().to_owned());
            }
        }
    }
    let rad = radiation(opts, &meta, false)?;
    let (x, y, weights) = checked_profile(&text, false)?;
    Ok(vec![Scan {
        fixed_background: None,
        background_anchors: None,
        bank: None,
        x,
        y,
        weights,
        radiation: rad,
        meta,
    }])
}

//! Full-profile core adapted from the user-supplied xrd-fit 0.9.3 archive.
//! No GUI, shell commands, output directories, or project-specific phase choices.
pub mod background;
pub mod crystal;
pub mod fit;
pub mod scan;

use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashSet},
    io::{Read, Write},
    path::Path,
    time::Instant,
};
pub const ENGINE_VERSION: &str = "apio-xrd-1";
pub const MAX_POINTS: usize = 200_000;
pub const MAX_INPUT: usize = 32 * 1024 * 1024;
pub const MAX_OUTPUT: usize = 96 * 1024 * 1024;

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct CifInput {
    pub id: String,
    pub name: String,
    pub text: String,
}
#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    pub min_angle: f64,
    pub max_angle: f64,
    pub wavelength: f64,
    pub wavelength2: Option<f64>,
    pub ratio: f64,
    pub background_step: f64,
    pub background_flex: f64,
    pub cell_range: f64,
    pub zero_range: f64,
    pub layered: bool,
    pub instrument: Option<[f64; 3]>,
    pub wpd: bool,
    pub anchors: Option<background::AnchorSet>,
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct FitRequest {
    pub x: Vec<f64>,
    pub y: Vec<f64>,
    pub weights: Option<Vec<f64>>,
    pub phases: Vec<CifInput>,
    pub settings: Settings,
}
#[derive(Deserialize, Serialize)]
#[serde(tag = "action", rename_all = "kebab-case", deny_unknown_fields)]
pub enum WorkerRequest {
    Fit { request: FitRequest },
    Read { name: String, bytes: Vec<u8> },
}
#[derive(Serialize)]
pub struct PhaseCurve {
    pub phase_id: String,
    pub name: String,
    pub values: Vec<f64>,
}
#[derive(Serialize)]
pub struct WpdResult {
    pub summary: fit::wpd::Decomposition,
    pub profile: Vec<f64>,
    pub background: Vec<f64>,
    pub residual: Vec<f64>,
}
#[derive(Serialize)]
pub struct FitResult {
    pub engine_version: &'static str,
    pub x: Vec<f64>,
    pub observed: Vec<f64>,
    pub calculated: Vec<f64>,
    pub background: Vec<f64>,
    pub residual: Vec<f64>,
    pub weights: Vec<f64>,
    pub contributions: Vec<PhaseCurve>,
    pub phases: Vec<fit::PhaseResult>,
    pub rwp_pct: f64,
    pub zero_shift_deg: f64,
    pub notes: Vec<String>,
    pub composition_sensitive: bool,
    pub background_diagnostics: Option<background::Diagnostics>,
    pub elapsed_ms: f64,
    pub wpd: Option<WpdResult>,
}
#[derive(Serialize)]
pub struct ImportedScan {
    pub bank: Option<u32>,
    pub x: Vec<f64>,
    pub y: Vec<f64>,
    pub weights: Vec<f64>,
    pub radiation: scan::Radiation,
    pub meta: BTreeMap<String, String>,
}

pub fn validate(r: &FitRequest) -> Result<()> {
    ensure!(
        (40..=MAX_POINTS).contains(&r.x.len()) && r.x.len() == r.y.len(),
        "XRD_POINTS: expected 40..200000 observations"
    );
    ensure!(
        r.x.iter().all(|v| v.is_finite() && (0.0..180.).contains(v))
            && r.x.windows(2).all(|p| p[0] < p[1]),
        "XRD_GRID: 2theta must strictly increase in degrees"
    );
    ensure!(
        r.y.iter().all(|v| v.is_finite() && *v >= 0.) && r.y.iter().any(|v| *v > 0.),
        "XRD_INTENSITY: expected nonnegative unsmoothed counts"
    );
    if let Some(w) = &r.weights {
        ensure!(
            w.len() == r.x.len() && w.iter().all(|v| v.is_finite() && *v > 0.),
            "XRD_WEIGHTS: invalid weights"
        )
    }
    let s = &r.settings;
    ensure!(
        [
            s.min_angle,
            s.max_angle,
            s.wavelength,
            s.ratio,
            s.background_step,
            s.background_flex,
            s.cell_range,
            s.zero_range
        ]
        .iter()
        .all(|v| v.is_finite()),
        "XRD_SETTINGS: nonfinite parameter"
    );
    ensure!(
        0. <= s.min_angle
            && s.min_angle < s.max_angle
            && s.max_angle <= 170.
            && r.x
                .iter()
                .filter(|x| **x >= s.min_angle && **x <= s.max_angle)
                .count()
                >= 40,
        "XRD_RANGE: expected 40 points in 0..170 degrees"
    );
    ensure!(
        (0.1..=5.).contains(&s.wavelength)
            && s.wavelength2
                .is_none_or(|v| v.is_finite() && (0.1..=5.).contains(&v))
            && (0.0..=100.).contains(&s.ratio),
        "XRD_RADIATION: invalid wavelength or doublet ratio"
    );
    ensure!(
        (2.0..=180.).contains(&s.background_step)
            && (0.0..=10.).contains(&s.background_flex)
            && (0.0..=0.5).contains(&s.cell_range)
            && (0.0..=1.).contains(&s.zero_range),
        "XRD_SETTINGS: parameter outside supported range"
    );
    if let Some(a) = &s.anchors {
        background::validate(&a.anchors)?;
    }
    if let Some([u, v, w]) = s.instrument {
        ensure!(
            [u, v, w].iter().all(|v| v.is_finite()),
            "XRD_INSTRUMENT: nonfinite coefficients"
        );
        let lo = (s.min_angle.to_radians() / 2.).tan();
        let hi = (s.max_angle.to_radians() / 2.).tan();
        let mut at = vec![lo, hi];
        if u > 0. {
            at.push((-v / (2. * u)).clamp(lo, hi))
        }
        ensure!(
            at.iter().all(|t| u * t * t + v * t + w >= 0.),
            "XRD_INSTRUMENT: Gaussian variance must be nonnegative throughout the range"
        );
    }
    ensure!(
        (1..=6).contains(&r.phases.len()),
        "XRD_PHASES: choose 1..6 phases"
    );
    let mut ids = HashSet::new();
    for p in &r.phases {
        ensure!(
            !p.id.is_empty()
                && p.id.len() <= 128
                && p.id
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"-_".contains(&c))
                && ids.insert(&p.id),
            "XRD_PHASES: invalid or duplicate phase id"
        );
        ensure!(
            !p.name.trim().is_empty()
                && p.name.chars().count() <= 300
                && p.text.len() <= 1024 * 1024,
            "XRD_CIF: invalid name or CIF larger than 1 MiB"
        );
    }
    Ok(())
}
pub fn calculate(r: FitRequest, mut progress: impl FnMut(&str)) -> Result<FitResult> {
    validate(&r)?;
    let started = Instant::now();
    let s = &r.settings;
    progress("phases");
    let wave_min = s
        .wavelength2
        .filter(|_| s.ratio > 0.)
        .map_or(s.wavelength, |v| v.min(s.wavelength));
    let dmin = 0.8 * wave_min / (2. * ((s.max_angle + 10.).min(178.).to_radians() / 2.).sin());
    let mut phases = Vec::new();
    for p in &r.phases {
        let mut phase =
            crystal::Phase::read_text(Path::new(&format!("{}.cif", p.id)), &p.text, dmin)
                .with_context(|| format!("XRD_CIF: {}", p.name))?;
        phase.name = p.name.clone();
        ensure!(
            phases
                .iter()
                .all(|previous: &crystal::Phase| !previous.same_prototype(&phase)),
            "XRD_DUPLICATE_PROTOTYPE: compare equivalent structures in separate fits"
        );
        phases.push(phase);
    }
    let mut radiation = scan::Radiation {
        wavelengths_a: vec![s.wavelength],
        relative_intensity: vec![1.],
        source: "explicit APIO settings".into(),
    };
    if let Some(w) = s.wavelength2.filter(|_| s.ratio > 0.) {
        radiation.wavelengths_a.push(w);
        radiation.relative_intensity = vec![1. / (1. + s.ratio), s.ratio / (1. + s.ratio)]
    }
    let weights = r
        .weights
        .unwrap_or_else(|| r.y.iter().map(|y| 1. / y.max(1.)).collect());
    let scan = scan::Scan {
        bank: None,
        x: r.x,
        y: r.y,
        weights,
        radiation,
        meta: BTreeMap::new(),
        background_anchors: s.anchors.clone(),
        fixed_background: None,
    };
    let opt = fit::Options {
        max_phases: phases.len(),
        beam: 4,
        min_angle: s.min_angle,
        max_angle: s.max_angle,
        background: s.background_step,
        anchored_background: true,
        background_flex: s.background_flex,
        cell_range: s.cell_range,
        zero_range: s.zero_range,
        layered: s.layered,
        instrument: s.instrument,
    };
    progress("fit");
    let fit = fit::run(
        &scan,
        &phases,
        opt,
        Some(&(0..phases.len()).collect::<Vec<_>>()),
    )?;
    let wpd = if s.wpd {
        progress("wpd");
        let input = scan::Scan {
            bank: None,
            x: fit.x.clone(),
            y: fit.y.clone(),
            weights: fit.weights.clone(),
            radiation: scan.radiation.clone(),
            meta: BTreeMap::new(),
            background_anchors: None,
            fixed_background: Some(fit.background.clone()),
        };
        // Match the archived workflow: condition the starting cells/widths against
        // the retained background before freeing the reflection areas.
        let wpd_opt = fit::Options {
            anchored_background: false,
            layered: false,
            ..opt
        };
        let fixed_start = fit::run(
            &input,
            &phases,
            wpd_opt,
            Some(&(0..phases.len()).collect::<Vec<_>>()),
        )?;
        let mut summary = fit::wpd::run(&input, &phases, wpd_opt, &fixed_start, true)?;
        let profile = std::mem::take(&mut summary.profile);
        let background = std::mem::take(&mut summary.background);
        ensure!(
            background
                .iter()
                .zip(&fit.background)
                .all(|(a, b)| (a - b).abs() < 1e-7),
            "XRD_WPD_BACKGROUND: fixed background changed"
        );
        let residual = fit.y.iter().zip(&profile).map(|(a, b)| a - b).collect();
        Some(WpdResult {
            summary,
            profile,
            background,
            residual,
        })
    } else {
        None
    };
    ensure!(
        fit.x
            .iter()
            .chain(&fit.y)
            .chain(&fit.fit)
            .chain(&fit.background)
            .chain(&fit.weights)
            .all(|v| v.is_finite())
            && fit.rwp.is_finite(),
        "XRD_NUMERIC: nonfinite result"
    );
    let indices = fit.phase_indices();
    let contributions = fit
        .contributions
        .into_iter()
        .zip(indices)
        .map(|(values, i)| PhaseCurve {
            phase_id: r.phases[i].id.clone(),
            name: r.phases[i].name.clone(),
            values,
        })
        .collect();
    let residual = fit.y.iter().zip(&fit.fit).map(|(a, b)| a - b).collect();
    Ok(FitResult {
        engine_version: ENGINE_VERSION,
        x: fit.x,
        observed: fit.y,
        calculated: fit.fit,
        background: fit.background,
        residual,
        weights: fit.weights,
        contributions,
        phases: fit.phases,
        rwp_pct: fit.rwp,
        zero_shift_deg: fit.zero,
        notes: fit.notes,
        composition_sensitive: fit.composition_sensitive,
        background_diagnostics: fit.background_diagnostics,
        elapsed_ms: started.elapsed().as_secs_f64() * 1000.,
        wpd,
    })
}
pub fn import(name: &str, bytes: &[u8]) -> Result<Vec<ImportedScan>> {
    ensure!(
        bytes.len() <= 16 * 1024 * 1024,
        "XRD_IMPORT_SIZE: maximum 16 MiB"
    );
    let scans = scan::read_bytes(
        name,
        bytes,
        scan::ReadOptions {
            wavelength: None,
            wavelength2: None,
            ratio: None,
        },
    )?;
    ensure!(
        scans.len() <= 16 && scans.iter().map(|s| s.x.len()).sum::<usize>() <= MAX_POINTS,
        "XRD_POINTS: maximum 200000 points across 16 banks"
    );
    Ok(scans
        .into_iter()
        .map(|s| ImportedScan {
            bank: s.bank,
            x: s.x,
            y: s.y,
            weights: s.weights,
            radiation: s.radiation,
            meta: s.meta,
        })
        .collect())
}
/// One request per isolated process. Progress is stages, never simulated percent.
pub fn serve() -> Result<()> {
    let mut bytes = Vec::new();
    std::io::stdin()
        .take(MAX_INPUT as u64 + 1)
        .read_to_end(&mut bytes)?;
    ensure!(bytes.len() <= MAX_INPUT, "XRD_REQUEST_TOO_LARGE");
    let request: WorkerRequest = serde_json::from_slice(&bytes)?;
    let value = match request {
        WorkerRequest::Fit { request } => serde_json::to_vec(&calculate(request, |stage| {
            println!("P{stage}");
            let _ = std::io::stdout().flush();
        })?)?,
        WorkerRequest::Read { name, bytes } => serde_json::to_vec(&import(&name, &bytes)?)?,
    };
    ensure!(value.len() <= MAX_OUTPUT, "XRD_RESULT_TOO_LARGE");
    let stdout = std::io::stdout();
    let mut out = stdout.lock();
    out.write_all(b"R")?;
    out.write_all(&value)?;
    out.flush()?;
    Ok(())
}

#[cfg(test)]
mod api_tests {
    use super::*;
    fn request() -> FitRequest {
        FitRequest {
            x: (0..80).map(|i| 10. + i as f64 * 0.01).collect(),
            y: vec![10.; 80],
            weights: None,
            phases: vec![CifInput {
                id: "phase".into(),
                name: "Phase".into(),
                text: "data_phase".into(),
            }],
            settings: Settings {
                min_angle: 10.,
                max_angle: 11.,
                wavelength: 1.5406,
                wavelength2: None,
                ratio: 0.,
                background_step: 3.,
                background_flex: 1.,
                cell_range: 0.04,
                zero_range: 0.15,
                layered: false,
                instrument: None,
                wpd: false,
                anchors: None,
            },
        }
    }
    #[test]
    fn rejects_invalid_grid_radiation_weights_and_instrument() {
        let mut r = request();
        assert!(validate(&r).is_ok());
        r.x[3] = r.x[2];
        assert!(validate(&r).is_err());
        r = request();
        r.settings.wavelength = 0.;
        assert!(validate(&r).is_err());
        r = request();
        r.weights = Some(vec![0.; 80]);
        assert!(validate(&r).is_err());
        r = request();
        r.settings.instrument = Some([0., 0., -1.]);
        assert!(validate(&r).is_err());
    }
    #[test]
    fn import_never_assumes_copper_for_an_unknown_txt() {
        let bytes = (0..100)
            .map(|i| format!("{} 10\n", 10. + i as f64 * 0.1))
            .collect::<String>();
        assert!(import("scan.txt", bytes.as_bytes()).is_err());
        let bytes = format!("Lambda1=1.5406\n{bytes}");
        assert_eq!(
            import("scan.txt", bytes.as_bytes()).unwrap()[0].x.len(),
            100
        );
    }
    #[test]
    fn rejects_missing_or_duplicate_phases() {
        let mut r = request();
        r.phases.clear();
        assert!(validate(&r).is_err());
        r = request();
        r.phases.push(r.phases[0].clone());
        assert!(validate(&r).is_err());
    }
}

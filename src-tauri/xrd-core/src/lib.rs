//! Full-profile core adapted from the user-supplied xrd-fit 0.9.3 archive.
//! No GUI, shell commands, output directories, or project-specific phase choices.
pub mod archive_replay;
pub mod background;
pub mod broadening;
pub mod broadening_profiles;
pub mod broadening_wire;
pub mod calibration;
pub mod crystal;
pub mod decomposition;
pub mod exclusions;
pub mod fcj;
pub mod fit;
pub mod isolated_profile;
mod joint_structure_wire;
pub mod least_squares;
pub mod lp_variation;
pub mod parameters;
pub mod phase_fraction;
mod physical_pawley_wire;
pub mod profile;
mod profile_sum;
pub mod refinement;
pub mod rmrsln;
pub mod scan;
pub mod scherrer;
pub mod split_pseudo_voigt;
mod structural_projection;
mod structure_catalog_wire;
mod structure_fit_wire;
pub mod structure_input;
mod structure_inspect_wire;
mod structure_lp_wire;
mod synthetic_mixture_wire;
mod synthetic_spectrum_mixture_wire;
mod vesta_preview;
mod wire;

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

/// One fixed discrete line, not a source-broadening model.
#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct RadiationLine {
    #[serde(deserialize_with = "wire::float", serialize_with = "wire::write_float")]
    pub wavelength_a: f64,
    #[serde(deserialize_with = "wire::float", serialize_with = "wire::write_float")]
    pub relative_intensity: f64,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decomposition: Option<decomposition::Recipe>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fcj_geometry: Option<fcj::Geometry>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile_model: Option<profile::ProfileModel>,
    #[serde(deserialize_with = "wire::float")]
    pub min_angle: f64,
    #[serde(deserialize_with = "wire::float")]
    pub max_angle: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub radiation_lines: Option<Vec<RadiationLine>>,
    #[serde(deserialize_with = "wire::float")]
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
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "wire::ranges",
        serialize_with = "wire::write_ranges"
    )]
    pub excluded_ranges: Vec<[f64; 2]>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FitRequest {
    #[serde(deserialize_with = "wire::floats")]
    pub x: Vec<f64>,
    #[serde(deserialize_with = "wire::floats")]
    pub y: Vec<f64>,
    #[serde(default, deserialize_with = "wire::optional_floats")]
    pub weights: Option<Vec<f64>>,
    pub phases: Vec<CifInput>,
    pub settings: Settings,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refinement: Option<refinement::RefinementRecipe>,
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ParameterRequest {
    pub phases: Vec<CifInput>,
    pub settings: Settings,
}
#[derive(Deserialize, Serialize)]
#[serde(tag = "action", rename_all = "kebab-case", deny_unknown_fields)]
pub enum WorkerRequest {
    FitLargePhysicalPawleyProfileV1 {
        request: physical_pawley_wire::Request,
    },
    FitPhysicalPawleyV1 {
        request: physical_pawley_wire::Request,
    },
    PreviewVestaOperationsV1 {
        request: vesta_preview::Request,
    },
    FitSyntheticAngularSpectrumLpMixtureV1 {
        request: synthetic_spectrum_mixture_wire::AngularRequest,
    },
    FitSyntheticFixedSpectrumLpMixtureV1 {
        request: synthetic_spectrum_mixture_wire::Request,
    },
    FitSyntheticFixedLpMixtureV1 {
        request: synthetic_mixture_wire::Request,
    },
    PreviewStructureFixedAdpBbAreaLpV1 {
        request: structure_lp_wire::Request,
    },
    FitStructureFixedAdpBbAreaLpV1 {
        request: structure_fit_wire::bb_area_lp::Request,
    },
    SummarizeStructureCatalogFixedAdpV1 {
        request: structure_catalog_wire::Request,
    },
    SummarizeStructureCatalogV1 {
        request: structure_catalog_wire::Request,
    },
    InspectStructureFixedAdpV1 {
        request: structure_inspect_wire::Request,
    },
    InspectStructureV1 {
        request: structure_inspect_wire::Request,
    },
    FitStructureFixedAdpCatalogV1 {
        request: structure_fit_wire::CatalogBoundRequest,
    },
    FitStructureFixedAdpV1 {
        request: structure_fit_wire::Request,
    },
    FitJointStructureV1 {
        request: joint_structure_wire::Request,
    },
    FitStructureV1 {
        request: structure_fit_wire::Request,
    },
    ExportJointStructureCifV1 {
        request: joint_structure_wire::ExportRequest,
    },
    ExportStructureFitCifV1 {
        request: structure_fit_wire::export_cif::Request,
    },
    EstimateBroadeningV1 {
        request: broadening_wire::Request,
    },
    CalibrateWidths {
        #[serde(serialize_with = "calibration::write_wire_request")]
        request: calibration::CalibrationRequest,
    },
    Fit {
        request: FitRequest,
    },
    Read {
        name: String,
        bytes: Vec<u8>,
    },
    Parameters {
        phases: Vec<CifInput>,
        settings: Settings,
    },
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
    #[serde(skip_serializing_if = "Option::is_none")]
    pub decomposition: Option<decomposition::Report>,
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
    #[serde(skip_serializing_if = "Option::is_none")]
    pub refinement: Option<refinement::RefinementReport>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exclusions: Option<exclusions::ExclusionSummary>,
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
        r.settings.profile_model.is_none()
            || r.refinement.is_some()
            || r.settings.decomposition.is_some(),
        "XRD_PROFILE_REQUIRES_CONTROL"
    );
    if let Some(recipe) = &r.refinement {
        recipe.validate_version()?;
    }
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
    validate_model(&r.phases, &r.settings)?;
    if r.settings.decomposition.is_some() {
        decomposition::validate(&r.settings, r.refinement.is_some())?;
    }
    if !r.settings.excluded_ranges.is_empty() {
        ensure!(
            r.refinement.is_some() || r.settings.decomposition.is_some(),
            "XRD_EXCLUSION_REQUIRES_CONTROL"
        );
        let included: Vec<_> =
            r.x.iter()
                .enumerate()
                .filter(|(_, x)| {
                    **x >= r.settings.min_angle
                        && **x <= r.settings.max_angle
                        && !exclusions::contains(&r.settings.excluded_ranges, **x)
                })
                .map(|(i, _)| i)
                .collect();
        ensure!(
            included.len() >= 40,
            "XRD_RANGE: fewer than 40 nonexcluded observations"
        );
        ensure!(
            included.iter().any(|&i| r.y[i] > 0.),
            "XRD_INTENSITY: no positive nonexcluded signal"
        );
    }
    ensure!(
        r.x.iter()
            .filter(|x| **x >= r.settings.min_angle && **x <= r.settings.max_angle)
            .count()
            >= 40,
        "XRD_RANGE: expected 40 points in 0..170 degrees"
    );
    Ok(())
}
fn validate_model(phases: &[CifInput], s: &Settings) -> Result<()> {
    ensure!(
        s.radiation_lines.is_none() || s.decomposition.is_some(),
        "XRD_RADIATION_LINES_MODE: fixed lines require Pawley or Le Bail decomposition"
    );
    if s.profile_model == Some(profile::ProfileModel::FcjVoigt) {
        s.fcj_geometry.context("XRD_FCJ_GEOMETRY")?.ratios()?;
    } else {
        ensure!(s.fcj_geometry.is_none(), "XRD_FCJ_MODE");
    }

    if s.profile_model.is_some() && s.decomposition.is_none() {
        ensure!(s.instrument.is_some(), "XRD_PROFILE_INSTRUMENT");
        profile::validate_voigt_instrument(
            s.instrument.unwrap(),
            s.min_angle,
            s.max_angle,
            s.zero_range,
        )?;
    }
    exclusions::validate_ranges(&s.excluded_ranges)?;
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
        0. <= s.min_angle && s.min_angle < s.max_angle && s.max_angle <= 170.,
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
        (1..=6).contains(&phases.len()),
        "XRD_PHASES: choose 1..6 phases"
    );
    let mut ids = HashSet::new();
    for p in phases {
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
fn load_phases(inputs: &[CifInput], s: &Settings) -> Result<Vec<crystal::Phase>> {
    let wave_min = s
        .wavelength2
        .filter(|_| s.ratio > 0.)
        .map_or(s.wavelength, |v| v.min(s.wavelength));
    let dmin = 0.8 * wave_min / (2. * ((s.max_angle + 10.).min(178.).to_radians() / 2.).sin());
    let mut phases = Vec::new();
    for p in inputs {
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
    fcj::validate_search(&phases, s)?;
    Ok(phases)
}
fn options(s: &Settings, phase_count: usize) -> fit::Options {
    fit::Options {
        profile_model: s.profile_model,
        fcj_geometry: s.fcj_geometry,
        max_phases: phase_count,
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
    }
}
pub fn parameter_specs(request: ParameterRequest) -> Result<Vec<parameters::ParameterSpec>> {
    let s = &request.settings;
    ensure!(
        s.decomposition.is_none(),
        "XRD_DECOMPOSITION_PARAMETERS: use decomposition controls"
    );
    validate_model(&request.phases, s)?;
    let phases = load_phases(&request.phases, s)?;
    let ids = request
        .phases
        .iter()
        .map(|p| p.id.clone())
        .collect::<Vec<_>>();
    Ok(fit::refinement::specs(
        &phases,
        &ids,
        options(s, phases.len()),
    ))
}
pub fn calculate(r: FitRequest, mut progress: impl FnMut(&str)) -> Result<FitResult> {
    validate(&r)?;
    if r.settings.decomposition.is_some() {
        return decomposition::calculate(r, progress);
    }
    let started = Instant::now();
    let s = &r.settings;
    progress("phases");
    let phases = load_phases(&r.phases, s)?;
    let ids = r.phases.iter().map(|p| p.id.clone()).collect::<Vec<_>>();
    if let Some(recipe) = &r.refinement {
        parameters::ParameterRegistry::new(
            fit::refinement::specs(&phases, &ids, options(s, phases.len())),
            &recipe.overrides,
            &recipe.links,
        )?;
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
    let mut weights = r
        .weights
        .unwrap_or_else(|| r.y.iter().map(|y| 1. / y.max(1.)).collect());
    if !s.excluded_ranges.is_empty() {
        exclusions::apply_weights(&r.x, &mut weights, &s.excluded_ranges)?;
    }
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
        profile_model: s.profile_model,
        fcj_geometry: s.fcj_geometry,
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
    let fit = fit::run_with_refinement(
        &scan,
        &phases,
        opt,
        Some(&(0..phases.len()).collect::<Vec<_>>()),
        r.refinement
            .as_ref()
            .map(|recipe| fit::refinement::RefinementInput {
                recipe,
                ids: &ids,
                masked: !s.excluded_ranges.is_empty(),
            }),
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
            profile_model: None,
            fcj_geometry: None,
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
    let exclusions = (!s.excluded_ranges.is_empty()).then(|| {
        let included_count = fit.weights.iter().filter(|&&w| w > 0.).count();
        exclusions::ExclusionSummary {
            ranges: s.excluded_ranges.clone(),
            included_count,
            excluded_count: fit.x.len() - included_count,
        }
    });
    Ok(FitResult {
        decomposition: None,
        engine_version: if s.profile_model == Some(profile::ProfileModel::FcjVoigt) {
            "apio-xrd-6"
        } else if s.profile_model == Some(profile::ProfileModel::SplitVoigt) {
            "apio-xrd-5"
        } else if s.profile_model.is_some() {
            "apio-xrd-4"
        } else if exclusions.is_some() {
            "apio-xrd-3"
        } else if r.refinement.is_some() {
            "apio-xrd-2"
        } else {
            ENGINE_VERSION
        },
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
        refinement: fit.refinement,
        exclusions,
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
    let mut input = std::io::stdin();
    let mut prefix = [0; 4];
    input.read_exact(&mut prefix)?;
    let value = if &prefix == rmrsln::replay_wire::MAGIC {
        rmrsln::replay_wire::read_response(&mut input)?
    } else if &prefix == b"APRM" {
        let mut bytes = Vec::new();
        (&mut input)
            .take(rmrsln::MAX_ARCHIVE as u64 + 517)
            .read_to_end(&mut bytes)?;
        ensure!(bytes.len() <= rmrsln::MAX_ARCHIVE + 516, "RMRS_LIMIT");
        serde_json::to_vec(&rmrsln::read_frame(&bytes)?)?
    } else {
        let mut bytes = prefix.to_vec();
        (&mut input)
            .take(MAX_INPUT as u64 - 3)
            .read_to_end(&mut bytes)?;
        ensure!(bytes.len() <= MAX_INPUT, "XRD_REQUEST_TOO_LARGE");
        let request: WorkerRequest = serde_json::from_slice(&bytes)?;

        match request {
            WorkerRequest::FitLargePhysicalPawleyProfileV1 { request } => {
                serde_json::to_vec(&physical_pawley_wire::calculate_large(request)?)?
            }
            WorkerRequest::FitPhysicalPawleyV1 { request } => {
                serde_json::to_vec(&physical_pawley_wire::calculate(request)?)?
            }
            WorkerRequest::PreviewVestaOperationsV1 { request } => {
                serde_json::to_vec(&vesta_preview::preview(request)?)?
            }
            WorkerRequest::FitSyntheticAngularSpectrumLpMixtureV1 { request } => {
                serde_json::to_vec(&synthetic_spectrum_mixture_wire::calculate_angular(
                    request,
                )?)?
            }
            WorkerRequest::FitSyntheticFixedSpectrumLpMixtureV1 { request } => {
                serde_json::to_vec(&synthetic_spectrum_mixture_wire::calculate(request)?)?
            }
            WorkerRequest::FitSyntheticFixedLpMixtureV1 { request } => {
                serde_json::to_vec(&synthetic_mixture_wire::calculate(request)?)?
            }
            WorkerRequest::PreviewStructureFixedAdpBbAreaLpV1 { request } => {
                serde_json::to_vec(&structure_lp_wire::preview(request)?)?
            }
            WorkerRequest::FitStructureFixedAdpBbAreaLpV1 { request } => serde_json::to_vec(
                &structure_fit_wire::bb_area_lp::calculate(request, |stage| {
                    println!("P{stage}");
                    let _ = std::io::stdout().flush();
                })?,
            )?,
            WorkerRequest::SummarizeStructureCatalogFixedAdpV1 { request } => {
                serde_json::to_vec(&structure_catalog_wire::summarize_fixed_adp(request)?)?
            }
            WorkerRequest::SummarizeStructureCatalogV1 { request } => {
                serde_json::to_vec(&structure_catalog_wire::summarize(request)?)?
            }
            WorkerRequest::InspectStructureFixedAdpV1 { request } => {
                serde_json::to_vec(&structure_inspect_wire::inspect_fixed_adp(request)?)?
            }
            WorkerRequest::InspectStructureV1 { request } => {
                serde_json::to_vec(&structure_inspect_wire::inspect(request)?)?
            }
            WorkerRequest::FitStructureFixedAdpCatalogV1 { request } => serde_json::to_vec(
                &structure_fit_wire::calculate_fixed_adp_catalog(request, |stage| {
                    println!("P{stage}");
                    let _ = std::io::stdout().flush();
                })?,
            )?,
            WorkerRequest::FitStructureFixedAdpV1 { request } => serde_json::to_vec(
                &structure_fit_wire::calculate_fixed_adp(request, |stage| {
                    println!("P{stage}");
                    let _ = std::io::stdout().flush();
                })?,
            )?,
            WorkerRequest::FitJointStructureV1 { request } => {
                serde_json::to_vec(&joint_structure_wire::calculate(request, |stage| {
                    println!("P{stage}");
                    let _ = std::io::stdout().flush();
                })?)?
            }
            WorkerRequest::FitStructureV1 { request } => {
                serde_json::to_vec(&structure_fit_wire::calculate(request, |stage| {
                    println!("P{stage}");
                    let _ = std::io::stdout().flush();
                })?)?
            }
            WorkerRequest::ExportJointStructureCifV1 { request } => {
                serde_json::to_vec(&joint_structure_wire::export(request, |stage| {
                    println!("P{stage}");
                    let _ = std::io::stdout().flush();
                })?)?
            }
            WorkerRequest::ExportStructureFitCifV1 { request } => serde_json::to_vec(
                &structure_fit_wire::export_cif::calculate(request, |stage| {
                    println!("P{stage}");
                    let _ = std::io::stdout().flush();
                })?,
            )?,
            WorkerRequest::EstimateBroadeningV1 { request } => {
                serde_json::to_vec(&broadening_wire::calculate(request, |stage| {
                    println!("P{stage}");
                    let _ = std::io::stdout().flush();
                })?)?
            }
            WorkerRequest::CalibrateWidths { request } => {
                serde_json::to_vec(&calibration::calibrate(request)?)?
            }
            WorkerRequest::Fit { request } => serde_json::to_vec(&calculate(request, |stage| {
                println!("P{stage}");
                let _ = std::io::stdout().flush();
            })?)?,
            WorkerRequest::Read { name, bytes } => serde_json::to_vec(&import(&name, &bytes)?)?,
            WorkerRequest::Parameters { phases, settings } => {
                serde_json::to_vec(&parameter_specs(ParameterRequest { phases, settings })?)?
            }
        }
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
            refinement: None,
            phases: vec![CifInput {
                id: "phase".into(),
                name: "Phase".into(),
                text: "data_phase".into(),
            }],
            settings: Settings {
                decomposition: None,
                min_angle: 10.,
                max_angle: 11.,
                radiation_lines: None,
                wavelength: 1.5406,
                wavelength2: None,
                ratio: 0.,
                background_step: 3.,
                background_flex: 1.,
                cell_range: 0.04,
                zero_range: 0.15,
                layered: false,
                profile_model: None,
                fcj_geometry: None,
                instrument: None,
                wpd: false,
                anchors: None,
                excluded_ranges: Vec::new(),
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

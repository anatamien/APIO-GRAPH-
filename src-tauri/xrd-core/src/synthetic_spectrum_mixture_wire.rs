//! Conditional synthetic-only mixture with one fixed spectrum shared by all phases.
use crate::{
    phase_fraction::{PhaseColumn, ScaleConvention, SyntheticMixture, fit_synthetic_mixture_v1},
    structure_input::{
        ExplicitStructure, SyntheticAngularLorentzian, SyntheticSpectrumLine,
        SyntheticSpectrumRequest,
    },
    synthetic_mixture_wire::{Model, Origin},
    wire,
};
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashSet;

const MAX_TERMS: usize = 8_000_000;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    version: u32,
    lp_model: Model,
    origin: Origin,
    #[serde(deserialize_with = "wire::pair", serialize_with = "wire::write_pair")]
    center_bounds_deg: [f64; 2],
    #[serde(deserialize_with = "wire::float", serialize_with = "wire::write_float")]
    gaussian_fwhm_deg: f64,
    #[serde(deserialize_with = "wire::float", serialize_with = "wire::write_float")]
    lorentzian_fwhm_deg: f64,
    lines: Vec<Line>,
    #[serde(
        deserialize_with = "wire::floats",
        serialize_with = "wire::write_floats"
    )]
    x_deg: Vec<f64>,
    held_out: Vec<bool>,
    #[serde(
        deserialize_with = "wire::floats",
        serialize_with = "wire::write_floats"
    )]
    intensity: Vec<f64>,
    #[serde(
        deserialize_with = "wire::floats",
        serialize_with = "wire::write_floats"
    )]
    fixed_background: Vec<f64>,
    #[serde(
        deserialize_with = "wire::floats",
        serialize_with = "wire::write_floats"
    )]
    sigma: Vec<f64>,
    phases: Vec<Phase>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AngularRequest {
    mixture: Request,
    angular: Angular,
}

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Angular {
    #[serde(deserialize_with = "wire::pair", serialize_with = "wire::write_pair")]
    domain_two_theta_deg: [f64; 2],
    #[serde(deserialize_with = "wire::float", serialize_with = "wire::write_float")]
    high_fwhm_deg: f64,
}

#[derive(Serialize)]
struct AngularReport {
    #[serde(flatten)]
    law: Angular,
    #[serde(serialize_with = "wire::write_float")]
    low_fwhm_deg: f64,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Line {
    #[serde(deserialize_with = "wire::float", serialize_with = "wire::write_float")]
    wavelength_a: f64,
    #[serde(deserialize_with = "wire::float", serialize_with = "wire::write_float")]
    relative_weight: f64,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Phase {
    cif: String,
    source_sha256: String,
    operation_sha256: String,
    catalog_sha256_by_line: Vec<String>,
}

#[derive(Serialize)]
pub(crate) struct Report {
    version: u32,
    method: &'static str,
    support_status: &'static str,
    scientific_validation: &'static str,
    normalized_over: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    angular: Option<AngularReport>,
    lp_model: Model,
    origin: Origin,
    request_sha256: String,
    normalized_source_weights: Vec<f64>,
    train_rms_sigma: f64,
    held_out_rms_sigma: f64,
    training_condition: f64,
    phases: Vec<PhaseReport>,
}

#[derive(Serialize)]
struct PhaseReport {
    source_sha256: String,
    operation_sha256: String,
    phase_spectrum_sha256: String,
    cell_mass_u: f64,
    cell_volume_a3: f64,
    signed_center_counts: Vec<usize>,
    relative_weight_pct: f64,
    phase_scale: f64,
}

pub(crate) fn calculate(r: Request) -> Result<Report> {
    calculate_with_profile(r, None)
}

pub(crate) fn calculate_angular(r: AngularRequest) -> Result<Report> {
    calculate_with_profile(r.mixture, Some(r.angular))
}

fn calculate_with_profile(r: Request, angular: Option<Angular>) -> Result<Report> {
    ensure!(r.version == 1, "XRD_QPA_SPECTRUM_VERSION");
    let Origin::Synthetic { fixture_sha256 } = &r.origin;
    ensure!(
        fixture_sha256.len() == 64
            && fixture_sha256
                .bytes()
                .all(|b| matches!(b,b'0'..=b'9'|b'a'..=b'f')),
        "XRD_QPA_SPECTRUM_FIXTURE"
    );
    let p = r.phases.len();
    let n = r.x_deg.len();
    ensure!(
        (2..=6).contains(&p) && (p + 2..=crate::MAX_POINTS).contains(&n),
        "XRD_QPA_SPECTRUM_LIMIT"
    );
    ensure!(
        (2..=5).contains(&r.lines.len())
            && r.phases
                .iter()
                .all(|p| p.catalog_sha256_by_line.len() == r.lines.len()),
        "XRD_QPA_SPECTRUM_LINES"
    );
    ensure!(
        r.held_out.len() == n
            && r.sigma.len() == n
            && r.intensity.len() == n
            && r.fixed_background.len() == n
            && r.held_out.iter().filter(|&&b| b).count() >= 2
            && r.held_out.iter().filter(|&&b| !b).count() >= p
            && r.sigma.iter().all(|v| *v > 0. && v.is_finite())
            && r.fixed_background.iter().all(|&v| v >= 0. && v.is_finite())
            && r.intensity.iter().all(|v| v.is_finite()),
        "XRD_QPA_SPECTRUM_INPUT"
    );
    let mut budget = MAX_TERMS;
    let mut profiles = Vec::with_capacity(p);
    let mut unique = HashSet::with_capacity(p);
    for ph in &r.phases {
        ensure!(unique.insert(&ph.source_sha256), "XRD_QPA_DUPLICATE_PHASE");
        let s = ExplicitStructure::read(&ph.cif)?;
        let ls = r
            .lines
            .iter()
            .zip(&ph.catalog_sha256_by_line)
            .map(|(l, sha)| SyntheticSpectrumLine {
                wavelength_a: l.wavelength_a,
                relative_weight: l.relative_weight,
                catalog_sha256: sha,
            })
            .collect::<Vec<_>>();
        let (profile, [mass, volume], terms) = s.evaluate_synthetic_spectrum_for_mixture(
            SyntheticSpectrumRequest {
                source_sha256: &ph.source_sha256,
                operation_sha256: &ph.operation_sha256,
                edits: &[],
                two_theta_deg: &r.x_deg,
                center_bounds_deg: r.center_bounds_deg,
                gaussian_fwhm_deg: r.gaussian_fwhm_deg,
                lorentzian_fwhm_deg: r.lorentzian_fwhm_deg,
                lines: &ls,
            },
            budget,
            angular.map(|a| SyntheticAngularLorentzian {
                domain_two_theta_deg: a.domain_two_theta_deg,
                high_fwhm_deg: a.high_fwhm_deg,
            }),
        )?;
        budget -= terms;
        profiles.push((profile, mass, volume));
    }
    let columns = profiles
        .iter()
        .map(|(p, m, v)| PhaseColumn {
            values: p.values(),
            cell_mass_u: *m,
            cell_volume_a3: *v,
        })
        .collect::<Vec<_>>();
    let fitted = fit_synthetic_mixture_v1(SyntheticMixture {
        convention: ScaleConvention::RawStructureFactors,
        phases: &columns,
        intensity: &r.intensity,
        fixed_background: &r.fixed_background,
        sigma: &r.sigma,
        held_out: &r.held_out,
    })?;
    let encoded = serde_json::to_vec(&r)?;
    let mut digest = if let Some(a) = angular {
        let mut h = Sha256::new_with_prefix(b"APIO-SYNTHETIC-QPA-ANGULAR-SPECTRUM-1\0");
        for v in [
            a.domain_two_theta_deg[0],
            a.domain_two_theta_deg[1],
            a.high_fwhm_deg,
        ] {
            h.update(v.to_bits().to_le_bytes());
        }
        h
    } else {
        Sha256::new_with_prefix(b"APIO-SYNTHETIC-QPA-SPECTRUM-1\0")
    };
    digest.update((encoded.len() as u64).to_le_bytes());
    digest.update(encoded);
    let phases = r
        .phases
        .iter()
        .zip(&profiles)
        .enumerate()
        .map(|(i, (ph, (profile, m, v)))| {
            digest.update(profile.request_sha256().as_bytes());
            PhaseReport {
                source_sha256: ph.source_sha256.clone(),
                operation_sha256: ph.operation_sha256.clone(),
                phase_spectrum_sha256: profile.request_sha256().into(),
                cell_mass_u: *m,
                cell_volume_a3: *v,
                signed_center_counts: profile.signed_center_counts().to_vec(),
                relative_weight_pct: fitted.relative_weight_pct[i],
                phase_scale: fitted.phase_scales[i],
            }
        })
        .collect();
    Ok(Report {
        version: 1,
        method: if angular.is_some() {
            "synthetic-angular-spectrum-lp-mixture-v1"
        } else {
            "synthetic-fixed-spectrum-lp-mixture-v1"
        },
        support_status: "finite-only",
        scientific_validation: "not-evaluated",
        normalized_over: "included-crystalline-phases",
        angular: angular.map(|law| AngularReport {
            law,
            low_fwhm_deg: r.lorentzian_fwhm_deg,
        }),
        lp_model: r.lp_model,
        origin: r.origin,
        request_sha256: format!("{:x}", digest.finalize()),
        normalized_source_weights: profiles[0].0.normalized_weights().to_vec(),
        train_rms_sigma: fitted.train_rms_sigma,
        held_out_rms_sigma: fitted.held_out_rms_sigma,
        training_condition: fitted.training_condition,
        phases,
    })
}

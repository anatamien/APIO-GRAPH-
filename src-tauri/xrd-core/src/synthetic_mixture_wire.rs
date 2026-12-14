//! Fully synthetic fixed-structure mixture with one native area-LP law.
//! No certified mass fractions, inferred optics, or measured-data mode.
use crate::{
    lp_variation,
    phase_fraction::{StructuralMixture, fit_synthetic_structural_mixture_v1},
    structure_fit_wire::Geometry,
    structure_input::{
        BoundStructuralPhase, CatalogTailRequest, CenterSupport, ExplicitStructure,
        FixedProfileGeometry, FixedProfileRequest, SignedReflection, StandardizedTail,
    },
    wire,
};
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashSet;

const MAX_PHASES: usize = 6;
const MAX_ALL_TERMS: usize = 8_000_000;

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    version: u32,
    lp_model: Model,
    origin: Origin,
    #[serde(deserialize_with = "wire::pair", serialize_with = "wire::write_pair")]
    analysis_deg: [f64; 2],
    #[serde(deserialize_with = "wire::pair", serialize_with = "wire::write_pair")]
    reference_deg: [f64; 2],
    geometry: Geometry,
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

#[derive(Deserialize, Serialize)]
pub(crate) enum Model {
    #[serde(rename = "bb-area-unpolarized-4fp-v1")]
    UnpolarizedArea,
}

#[derive(Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
pub(crate) enum Origin {
    Synthetic { fixture_sha256: String },
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Phase {
    cif: String,
    source_sha256: String,
    operation_sha256: String,
    analysis_catalog_sha256: String,
    reference_catalog_sha256: String,
}

struct Plan<'a> {
    source: ExplicitStructure,
    phase: &'a Phase,
    analysis_signed_count: usize,
    reflections: Vec<SignedReflection>,
    reference_table_sha256: String,
}

impl Plan<'_> {
    fn project(&self, x: &[f64], geometry: FixedProfileGeometry) -> Result<BoundStructuralPhase> {
        self.source.evaluate_bound_phase_v1(FixedProfileRequest {
            source_sha256: &self.phase.source_sha256,
            operation_sha256: &self.phase.operation_sha256,
            edits: &[],
            two_theta_deg: x,
            geometry,
            signed_reflections: &self.reflections,
        })
    }
}

#[derive(Serialize)]
pub(crate) struct Report {
    version: u32,
    method: &'static str,
    support_status: &'static str,
    scientific_validation: &'static str,
    normalized_over: &'static str,
    lp_model: Model,
    origin: Origin,
    request_sha256: String,
    train_rms_sigma: f64,
    held_out_rms_sigma: f64,
    training_condition: f64,
    phases: Vec<PhaseReport>,
}

#[derive(Serialize)]
struct PhaseReport {
    source_sha256: String,
    operation_sha256: String,
    analysis_catalog_sha256: String,
    reference_catalog_sha256: String,
    reference_table_sha256: String,
    cell_mass_u: f64,
    cell_volume_a3: f64,
    analysis_signed_count: usize,
    reference_signed_count: usize,
    reference_scale: f64,
    relative_weight_pct: f64,
    tail: PhaseTail,
}

#[derive(Serialize)]
struct PhaseTail {
    added_signed_centers: usize,
    all: TailMetric,
    train: TailMetric,
    held_out: TailMetric,
}

#[derive(Serialize)]
struct TailMetric {
    points: usize,
    rms_sigma: f64,
    max_sigma: f64,
    max_point_index: Option<usize>,
}
impl From<StandardizedTail> for TailMetric {
    fn from(v: StandardizedTail) -> Self {
        Self {
            points: v.points,
            rms_sigma: v.rms_sigma,
            max_sigma: v.max_sigma,
            max_point_index: v.max_point_index,
        }
    }
}

pub(crate) fn calculate(r: Request) -> Result<Report> {
    ensure!(r.version == 1, "XRD_QPA_SYNTHETIC_VERSION");
    let Origin::Synthetic { fixture_sha256 } = &r.origin;
    ensure!(
        fixture_sha256.len() == 64
            && fixture_sha256
                .bytes()
                .all(|b| matches!(b,b'0'..=b'9'|b'a'..=b'f')),
        "XRD_QPA_SYNTHETIC_FIXTURE"
    );
    let [al, ah] = r.analysis_deg;
    let [rl, rh] = r.reference_deg;
    ensure!(
        rl >= 0. && rl < al && al < ah && ah < rh && rh < 180.,
        "XRD_QPA_FINITE_SUPPORT"
    );
    let x = &r.x_deg;
    let n = x.len();
    let p = r.phases.len();
    ensure!(
        (2..=MAX_PHASES).contains(&p) && (p + 2..=crate::MAX_POINTS).contains(&n),
        "XRD_QPA_SYNTHETIC_LIMIT"
    );
    ensure!(
        r.held_out.len() == n
            && r.sigma.len() == n
            && r.intensity.len() == n
            && r.fixed_background.len() == n
            && x.windows(2).all(|p| p[0] < p[1])
            && x.iter().all(|&d| d > al && d < ah)
            && r.held_out.iter().filter(|&&b| b).count() >= 2
            && r.held_out.iter().filter(|&&b| !b).count() >= p
            && r.sigma.iter().all(|v| *v > 0. && v.is_finite())
            && r.fixed_background.iter().all(|&v| v >= 0. && v.is_finite())
            && r.intensity.iter().all(|v| v.is_finite()),
        "XRD_QPA_SYNTHETIC_INPUT"
    );
    let g = FixedProfileGeometry {
        wavelength_a: r.geometry.wavelength_a,
        gaussian_fwhm_deg: r.geometry.gaussian_fwhm_deg,
        lorentzian_fwhm_deg: r.geometry.lorentzian_fwhm_deg,
    };

    let mut plans = Vec::with_capacity(p);
    let mut sources = HashSet::with_capacity(p);
    let mut terms = 0;
    for phase in &r.phases {
        ensure!(
            sources.insert(&phase.source_sha256),
            "XRD_QPA_DUPLICATE_PHASE"
        );
        // This v1 uses the strict scalar thermal input. No silent fixed-ADP
        // fallback; a different physical/source model needs explicit versioning.
        let source = ExplicitStructure::read(&phase.cif)?;
        let catalog = |l, h| {
            source.reflection_catalog_v1(
                &phase.source_sha256,
                &phase.operation_sha256,
                l,
                h,
                g.wavelength_a,
            )
        };
        let a = catalog(al, ah)?;
        let b = catalog(rl, rh)?;
        ensure!(
            a.sha256 == phase.analysis_catalog_sha256 && b.sha256 == phase.reference_catalog_sha256,
            "XRD_QPA_CATALOG_STALE"
        );
        ensure!(
            !a.reflections.is_empty() && !b.reflections.is_empty(),
            "XRD_QPA_CATALOG_EMPTY"
        );
        // Bound both the forward projection and the potential separate shell projection.
        let work = n
            .checked_mul(2 * b.reflections.len())
            .filter(|v| *v <= MAX_ALL_TERMS - terms)
            .ok_or_else(|| anyhow::anyhow!("XRD_QPA_SYNTHETIC_WORK_LIMIT"))?;
        terms += work;
        let mut table = Sha256::new_with_prefix(b"APIO-SYNTHETIC-QPA-BB-LP-TABLE-1\0");
        table.update(b.sha256.as_bytes());
        let refs = b
            .reflections
            .iter()
            .map(|rc| {
                let lp = lp_variation::coefficient(rc.two_theta_deg)?;
                for h in rc.hkl {
                    table.update(h.to_le_bytes());
                }
                table.update(rc.two_theta_deg.to_bits().to_le_bytes());
                table.update(lp.to_bits().to_le_bytes());
                Ok(SignedReflection {
                    hkl: rc.hkl,
                    lorentz_polarization: lp,
                })
            })
            .collect::<Result<Vec<_>>>()?;
        plans.push(Plan {
            source,
            phase,
            analysis_signed_count: a.reflections.len(),
            reflections: refs,
            reference_table_sha256: format!("{:x}", table.finalize()),
        });
    }
    let profiles = plans
        .iter()
        .map(|plan| plan.project(x, g))
        .collect::<Result<Vec<_>>>()?;
    let fit = fit_synthetic_structural_mixture_v1(StructuralMixture {
        phases: &profiles.iter().collect::<Vec<_>>(),
        two_theta_deg: x,
        intensity: &r.intensity,
        fixed_background: &r.fixed_background,
        sigma: &r.sigma,
        held_out: &r.held_out,
    })?;

    let mut digest = Sha256::new_with_prefix(b"APIO-SYNTHETIC-QPA-BB-LP-REQUEST-1\0");
    // All floats are written by our typed decimal serializers; hash typed
    // canonical data and the exact native tables, not client JSON order.
    let encoded = serde_json::to_vec(&r)?;
    digest.update((encoded.len() as u64).to_le_bytes());
    digest.update(encoded);
    let mut phases = Vec::with_capacity(p);
    for (i, (plan, profile)) in plans.iter().zip(&profiles).enumerate() {
        let ph = plan.phase;
        digest.update(plan.reference_table_sha256.as_bytes());
        // Fit once on reference support. Compute the added-shell signal at
        // the SAME scales; don't fit away omitted intensity on smaller support.
        let tail = plan.source.audit_catalog_tail_v1(CatalogTailRequest {
            source_sha256: &ph.source_sha256,
            operation_sha256: &ph.operation_sha256,
            edits: &[],
            geometry: g,
            analysis: CenterSupport {
                min_deg: al,
                max_deg: ah,
                sha256: &ph.analysis_catalog_sha256,
            },
            reference: CenterSupport {
                min_deg: rl,
                max_deg: rh,
                sha256: &ph.reference_catalog_sha256,
            },
            reference_reflections: &plan.reflections,
            two_theta_deg: x,
            sigma: &r.sigma,
            held_out: &r.held_out,
            fixed_scale: fit.phase_scales[i],
        })?;
        phases.push(PhaseReport {
            source_sha256: ph.source_sha256.clone(),
            operation_sha256: ph.operation_sha256.clone(),
            analysis_catalog_sha256: ph.analysis_catalog_sha256.clone(),
            reference_catalog_sha256: ph.reference_catalog_sha256.clone(),
            reference_table_sha256: plan.reference_table_sha256.clone(),
            cell_mass_u: profile.cell_mass_u(),
            cell_volume_a3: profile.cell_volume_a3(),
            analysis_signed_count: plan.analysis_signed_count,
            reference_signed_count: plan.reflections.len(),
            reference_scale: fit.phase_scales[i],
            relative_weight_pct: fit.relative_weight_pct[i],
            tail: PhaseTail {
                added_signed_centers: tail.added_signed_centers,
                all: tail.all.into(),
                train: tail.train.into(),
                held_out: tail.held_out.into(),
            },
        });
    }
    Ok(Report {
        version: 1,
        method: "synthetic-fixed-lp-mixture-v1",
        support_status: "finite-only",
        scientific_validation: "not-evaluated",
        normalized_over: "included-crystalline-phases",
        lp_model: r.lp_model,
        origin: r.origin,
        request_sha256: format!("{:x}", digest.finalize()),
        train_rms_sigma: fit.train_rms_sigma,
        held_out_rms_sigma: fit.held_out_rms_sigma,
        training_condition: fit.training_condition,
        phases,
    })
}

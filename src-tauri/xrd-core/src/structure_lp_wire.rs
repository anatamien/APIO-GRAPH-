//! Read-only numerical preview for an explicitly hypothetical LP model.
//! It neither corrects observations nor validates instrument provenance.
use crate::{
    lp_variation::{self, Subset},
    structure_fit_wire::{CatalogBinding, Geometry},
    structure_input::{ExplicitStructure, FixedProfileGeometry, ReflectionCatalog},
    wire,
};
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

const MODEL: &str = "bb-area-unpolarized-4fp-v1";
const QUADRATURE: &str = "contiguous-trapezoid-deg-v1";

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub(crate) version: u32,
    pub(crate) cif: String,
    pub(crate) source_sha256: String,
    pub(crate) operation_sha256: String,
    pub(crate) catalog: CatalogBinding,
    pub(crate) geometry: Geometry,
    #[serde(
        deserialize_with = "wire::floats",
        serialize_with = "wire::write_floats"
    )]
    pub(crate) x_deg: Vec<f64>,
    pub(crate) held_out: Vec<bool>,
    quadrature: Quadrature,
    lp: Model,
}

#[derive(Clone, Copy, Deserialize, Serialize)]
enum Quadrature {
    #[serde(rename = "contiguous-trapezoid-deg-v1")]
    ContiguousTrapezoid,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Model {
    model: AreaModel,
    origin: Origin,
}

#[derive(Clone, Copy, Deserialize, Serialize)]
enum AreaModel {
    #[serde(rename = "bb-area-unpolarized-4fp-v1")]
    Unpolarized,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
enum Origin {
    Synthetic { fixture_sha256: String },
}

#[derive(Serialize)]
pub(crate) struct Report {
    version: u32,
    method: &'static str,
    model: AreaModel,
    origin: Origin,
    quadrature: Quadrature,
    support_status: &'static str,
    scientific_validation: &'static str,
    source_sha256: String,
    operation_sha256: String,
    catalog_sha256: String,
    input_sha256: String,
    table_sha256: String,
    pub(crate) preview_sha256: String,
    signed_center_count: usize,
    fixed_anisotropic_count: usize,
    center_span_deg: [f64; 2],
    lp_span: [f64; 2],
    train: Partition,
    held_out: Partition,
}

#[derive(Serialize)]
struct Partition {
    rows: usize,
    maximum: f64,
    worst_hkl: [i32; 3],
    worst_index: usize,
    worst_center_deg: f64,
    worst_lp_factor: f64,
    worst_kernel_mass: f64,
    worst_underflow_rows: usize,
}

pub(crate) fn preview(request: Request) -> Result<Report> {
    evaluate(&request, |_, _| {})
}

/// The signed-row sink is private to the worker. A standalone preview need
/// not allocate a second table; a fit consumes the exact values hashed below.
pub(crate) fn evaluate(request: &Request, mut row: impl FnMut([i32; 3], f64)) -> Result<Report> {
    ensure!(request.version == 1, "XRD_LP_PREVIEW_VERSION");
    let Origin::Synthetic { fixture_sha256 } = &request.lp.origin;
    ensure!(
        fixture_sha256.len() == 64
            && fixture_sha256
                .bytes()
                .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')),
        "XRD_LP_PREVIEW_FIXTURE"
    );
    let x = &request.x_deg;
    let h = &request.held_out;
    ensure!(
        (4..=crate::MAX_POINTS).contains(&x.len())
            && x.len() == h.len()
            && !h[0]
            && !h[h.len() - 1]
            && h.iter().filter(|&&b| b).take(2).count() == 2
            && x.windows(2).all(|pair| pair[0] < pair[1])
            && x.iter().all(|&d| d > 0.
                && d < 180.
                && d > request.catalog.min_two_theta_deg
                && d < request.catalog.max_two_theta_deg),
        "XRD_LP_PREVIEW_GRID"
    );

    let source = ExplicitStructure::read_with_fixed_adp_v1(&request.cif)?;
    let g = &request.geometry;
    let catalog = source.reflection_catalog_v1(
        &request.source_sha256,
        &request.operation_sha256,
        request.catalog.min_two_theta_deg,
        request.catalog.max_two_theta_deg,
        g.wavelength_a,
    )?;
    ensure!(
        catalog.sha256 == request.catalog.catalog_sha256,
        "XRD_LP_PREVIEW_STALE"
    );
    ensure!(
        !catalog.reflections.is_empty(),
        "XRD_LP_PREVIEW_EMPTY_CATALOG"
    );

    // Construct the quadrature on the entire supplied contiguous grid. A
    // held-out row does not move its neighbors or fill gaps in training rows.
    let quadrature = (0..x.len())
        .map(|i| (x[(i + 1).min(x.len() - 1)] - x[i.saturating_sub(1)]) * 0.5)
        .collect::<Vec<_>>();
    let centers = catalog
        .reflections
        .iter()
        .map(|r| r.two_theta_deg)
        .collect::<Vec<_>>();
    let variation = lp_variation::diagnose(
        x,
        &centers,
        &quadrature,
        Some(h),
        FixedProfileGeometry {
            wavelength_a: g.wavelength_a,
            gaussian_fwhm_deg: g.gaussian_fwhm_deg,
            lorentzian_fwhm_deg: g.lorentzian_fwhm_deg,
        },
    )?;

    let mut table = Sha256::new_with_prefix(b"APIO-SYNTHETIC-BB-AREA-LP-TABLE-1\0");
    put_str(&mut table, MODEL);
    put_str(&mut table, &catalog.sha256);
    put_count(&mut table, centers.len());
    let mut lp_span = [f64::INFINITY, 0_f64];
    for r in &catalog.reflections {
        let factor = lp_variation::coefficient(r.two_theta_deg)?;
        row(r.hkl, factor);
        for idx in r.hkl {
            table.update(idx.to_le_bytes());
        }
        for v in [r.two_theta_deg, factor] {
            put_f64(&mut table, v);
        }
        lp_span = [lp_span[0].min(factor), lp_span[1].max(factor)];
    }
    let table = table.finalize();
    let mut input = Sha256::new_with_prefix(b"APIO-SYNTHETIC-BB-AREA-LP-INPUT-1\0");
    for s in [
        &request.source_sha256[..],
        &request.operation_sha256[..],
        &catalog.sha256,
        MODEL,
        QUADRATURE,
        "synthetic",
        fixture_sha256,
    ] {
        put_str(&mut input, s);
    }
    for v in [
        request.catalog.min_two_theta_deg,
        request.catalog.max_two_theta_deg,
        g.wavelength_a,
        g.gaussian_fwhm_deg,
        g.lorentzian_fwhm_deg,
    ] {
        put_f64(&mut input, v);
    }
    put_count(&mut input, x.len());
    for (&d, &held) in x.iter().zip(h) {
        put_f64(&mut input, d);
        input.update([u8::from(held)]);
    }
    let input = input.finalize();
    let mut preview = Sha256::new_with_prefix(b"APIO-SYNTHETIC-BB-AREA-LP-PREVIEW-1\0");
    preview.update(input);
    preview.update(table);
    let center_span_deg = centers
        .iter()
        .fold([f64::INFINITY, 0_f64], |[min, max], &d| {
            [min.min(d), max.max(d)]
        });
    let peak = |is_held| {
        quadrature
            .iter()
            .zip(h)
            .filter(|(_, b)| **b == is_held)
            .map(|(w, _)| *w)
            .fold(0., f64::max)
    };
    let train = partition(&variation.train, &catalog, peak(false))?;
    let held = variation
        .held_out
        .ok_or_else(|| anyhow::anyhow!("XRD_LP_PREVIEW_GRID"))?;
    let held_out = partition(&held, &catalog, peak(true))?;
    Ok(Report {
        version: 1,
        method: "synthetic-fixed-adp-bb-area-lp-preview-v1",
        model: request.lp.model,
        origin: request.lp.origin.clone(),
        quadrature: request.quadrature,
        support_status: "finite-only",
        scientific_validation: "not-evaluated",
        source_sha256: request.source_sha256.clone(),
        operation_sha256: request.operation_sha256.clone(),
        catalog_sha256: catalog.sha256,
        input_sha256: format!("{input:x}"),
        table_sha256: format!("{table:x}"),
        preview_sha256: format!("{:x}", preview.finalize()),
        signed_center_count: centers.len(),
        fixed_anisotropic_count: source.fixed_anisotropic_count(),
        center_span_deg,
        lp_span,
        train,
        held_out,
    })
}

fn partition(subset: &Subset, catalog: &ReflectionCatalog, peak_weight: f64) -> Result<Partition> {
    let k = subset.worst_index;
    let r = &catalog.reflections[k];
    let worst_kernel_mass = subset.normalized_kernel_mass[k] * peak_weight;
    ensure!(worst_kernel_mass.is_normal(), "XRD_LP_PREVIEW_MASS");
    Ok(Partition {
        rows: subset.rows,
        maximum: subset.maximum,
        worst_hkl: r.hkl,
        worst_index: k,
        worst_center_deg: r.two_theta_deg,
        worst_lp_factor: lp_variation::coefficient(r.two_theta_deg)?,
        worst_kernel_mass,
        worst_underflow_rows: subset.underflow_rows[k],
    })
}

fn put_count(hash: &mut Sha256, n: usize) {
    hash.update((n as u64).to_le_bytes());
}
fn put_str(hash: &mut Sha256, s: &str) {
    put_count(hash, s.len());
    hash.update(s.as_bytes());
}
fn put_f64(hash: &mut Sha256, v: f64) {
    hash.update(v.to_bits().to_le_bytes());
}

//! Fixed mono-line profiles from an explicitly reviewed structural model.
use super::{ExplicitStructure, SiteEdit, candidate::PreparedCandidate};
use crate::structural_projection::v1::{Geometry, SignedLp, preflight, prepare_signed, project};
use anyhow::{Result, ensure};
use sha2::{Digest, Sha256};

#[derive(Clone, Copy, Debug)]
pub struct FixedProfileGeometry {
    pub wavelength_a: f64,
    pub gaussian_fwhm_deg: f64,
    pub lorentzian_fwhm_deg: f64,
}

impl FixedProfileGeometry {
    fn raw(self) -> Geometry {
        Geometry {
            wavelength_a: self.wavelength_a,
            gaussian_fwhm_deg: self.gaussian_fwhm_deg,
            lorentzian_fwhm_deg: self.lorentzian_fwhm_deg,
        }
    }

    pub(crate) fn exact_bits(self) -> [u64; 3] {
        [
            self.wavelength_a,
            self.gaussian_fwhm_deg,
            self.lorentzian_fwhm_deg,
        ]
        .map(f64::to_bits)
    }
}

/// One explicitly requested signed index. Include each signed index at most
/// once. The caller supplies its Lorentz-polarization factor and angular support.
#[derive(Clone, Copy, Debug)]
pub struct SignedReflection {
    pub hkl: [i32; 3],
    pub lorentz_polarization: f64,
}

pub struct FixedProfileRequest<'a> {
    pub source_sha256: &'a str,
    pub operation_sha256: &'a str,
    pub edits: &'a [SiteEdit],
    pub two_theta_deg: &'a [f64],
    pub geometry: FixedProfileGeometry,
    pub signed_reflections: &'a [SignedReflection],
}

/// The cell mass, cell volume and raw |F|² profile were produced from
/// the same expanded candidate. The reflection support and LP are still
/// the caller's explicit inputs, not verified experimental coverage.
#[derive(Debug)]
pub struct BoundStructuralPhase {
    source_sha256: String,
    operation_sha256: String,
    grid_sha256: [u8; 32],
    geometry: FixedProfileGeometry,
    cell_mass_u: f64,
    cell_volume_a3: f64,
    values: Vec<f64>,
}

impl BoundStructuralPhase {
    pub fn source_sha256(&self) -> &str {
        &self.source_sha256
    }
    pub fn operation_sha256(&self) -> &str {
        &self.operation_sha256
    }
    pub fn cell_mass_u(&self) -> f64 {
        self.cell_mass_u
    }
    pub fn cell_volume_a3(&self) -> f64 {
        self.cell_volume_a3
    }
    pub fn values(&self) -> &[f64] {
        &self.values
    }

    pub(crate) fn grid_sha256(&self) -> [u8; 32] {
        self.grid_sha256
    }
    pub(crate) fn geometry_bits(&self) -> [u64; 3] {
        self.geometry.exact_bits()
    }
}

pub(crate) fn structural_grid_sha256(x: &[f64]) -> [u8; 32] {
    let mut sha = Sha256::new_with_prefix(b"APIO-RAW-STRUCTURAL-PROFILE-GRID-1\0");
    sha.update((x.len() as u64).to_le_bytes());
    for d in x {
        sha.update(d.to_bits().to_le_bytes());
    }
    sha.finalize().into()
}

impl ExplicitStructure {
    /// Mono-line forward calculation on the original cell with constant Voigt
    /// widths, no background or fitted scale. The signed list defines the
    /// supplied reflection support, not a certificate of coverage. One
    /// density value per input angle, without window-area normalization.
    pub fn evaluate_profile(&self, request: FixedProfileRequest<'_>) -> Result<Vec<f64>> {
        let candidate = self.prepare_profile(&request)?;
        project_candidate(&request, &candidate)
    }

    /// Like the raw forward calculation, plus mass from each expanded,
    /// occupied atom and volume from the original three-dimensional metric.
    /// The mass convention is the natural elemental weights of the bundled
    /// table; an explicitly represented isotope without such a mass refuses
    /// instead of falling back to the element used for X-ray scattering.
    pub fn evaluate_bound_phase_v1(
        &self,
        request: FixedProfileRequest<'_>,
    ) -> Result<BoundStructuralPhase> {
        let candidate = self.prepare_profile(&request)?;
        let cell_mass_u = candidate.cell_mass_u()?;
        let cell_volume_a3 = candidate.cell.volume();
        ensure!(
            cell_volume_a3.is_normal() && cell_volume_a3 > 0.,
            "XRD_STRUCTURE_PHASE_VOLUME"
        );
        let values = project_candidate(&request, &candidate)?;
        Ok(BoundStructuralPhase {
            source_sha256: self.source_sha256().into(),
            operation_sha256: self.operation_sha256().into(),
            grid_sha256: structural_grid_sha256(request.two_theta_deg),
            geometry: request.geometry,
            cell_mass_u,
            cell_volume_a3,
            values,
        })
    }

    pub(super) fn prepare_profile(
        &self,
        request: &FixedProfileRequest<'_>,
    ) -> Result<PreparedCandidate<'_>> {
        preflight(
            request.two_theta_deg,
            request.geometry.raw(),
            request.signed_reflections.len(),
        )
        .map_err(|error| anyhow::anyhow!("XRD_STRUCTURE_FORWARD_PROFILE: {error:?}"))?;
        self.prepare_candidate(
            request.source_sha256,
            request.operation_sha256,
            request.edits,
        )
    }
}

pub(super) fn project_candidate(
    request: &FixedProfileRequest<'_>,
    candidate: &PreparedCandidate<'_>,
) -> Result<Vec<f64>> {
    let report_error = |error| anyhow::anyhow!("XRD_STRUCTURE_FORWARD_PROFILE: {error:?}");
    let hkls = request
        .signed_reflections
        .iter()
        .map(|r| r.hkl)
        .collect::<Vec<_>>();
    let corrections = request
        .signed_reflections
        .iter()
        .map(|r| SignedLp {
            hkl: r.hkl,
            lorentz_polarization: r.lorentz_polarization,
        })
        .collect::<Vec<_>>();
    let factors = candidate.evaluate(&hkls)?;
    let sticks = prepare_signed(&factors, &corrections).map_err(report_error)?;
    project(request.two_theta_deg, request.geometry.raw(), &sticks).map_err(report_error)
}

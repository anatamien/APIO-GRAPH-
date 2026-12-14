//! Conservative structure input for future refinement. The listed group is
//! authoritative in the supplied basis and origin; display labels are claims
//! in the file, not a basis transformation or an inferred setting.
//! This entry point does not replace the legacy crystal/profile reader.
use crate::crystal::adp::UStar;
use anyhow::{Context, Result, ensure};
use cifmi::{CifOptions, DiagnosticKind, SpaceGroupNames, Structure, SymOp, SymmetrySource};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

pub(crate) const MAX_CIF_BYTES: usize = 128 * 1024;
pub(crate) const MAX_TOKENS: usize = 4096;
pub(crate) const MAX_OPERATIONS: usize = 192;
pub(crate) const MAX_SITES: usize = 512;
pub(crate) const MAX_EXPANDED_ATOMS: usize = 4096;
const OPERATION_TAGS: [&str; 2] = [
    "_symmetry_equiv_pos_as_xyz",
    "_space_group_symop_operation_xyz",
];

#[derive(Debug)]
pub struct ExplicitStructure {
    parsed: Structure,
    operation_tag: String,
    operation_sha256: String,
    source_sha256: String,
    fixed_adp: BTreeMap<String, UStar>,
}

impl ExplicitStructure {
    pub fn read(text: &str) -> Result<Self> {
        Self::read_explicit(text, false)
    }

    fn read_explicit(text: &str, fixed_adp_path: bool) -> Result<Self> {
        preflight(text, fixed_adp_path)?;
        // Do not snap approximately matching thirds or broadly specialize a
        // nearly special coordinate. No VESTA repair is done on this path.
        let options = CifOptions {
            site_tolerance: 1e-9,
            frac_tolerance: 0.,
            occupancy_tolerance: 1.,
            special_position_tolerance: 1e-8,
            ..CifOptions::default()
        };
        let parsed = cifmi::read_cif_str(text, &options).context("XRD_STRUCTURE_CIF")?;
        let SymmetrySource::Listed { ref tag } = parsed.symmetry_source else {
            anyhow::bail!("XRD_STRUCTURE_EXPLICIT_SYMMETRY_REQUIRED");
        };
        ensure!(
            !parsed.operations.is_empty()
                && parsed.operations.len() <= MAX_OPERATIONS
                && parsed.sites.len() <= MAX_SITES
                && parsed.atoms.len() <= MAX_EXPANDED_ATOMS,
            "XRD_STRUCTURE_MODEL_LIMIT"
        );
        for diagnostic in &parsed.diagnostics {
            let refused = matches!(
                diagnostic.kind,
                DiagnosticKind::SpaceGroupMismatch
                    | DiagnosticKind::SettingChosen
                    | DiagnosticKind::CellSymmetryMismatch
                    | DiagnosticKind::DuplicateOperation
                    | DiagnosticKind::DuplicateDataName
                    | DiagnosticKind::PlaceholderRow
                    | DiagnosticKind::PseudoAtom
                    | DiagnosticKind::OverfullSite
                    | DiagnosticKind::AmbiguousSpecialPosition
                    | DiagnosticKind::IgnoredDisplacement
                    | DiagnosticKind::MultiplicityMismatch
                    | DiagnosticKind::CollidingAtoms
            ) || (fixed_adp_path && diagnostic.kind == DiagnosticKind::RepeatedAtom);
            ensure!(
                !refused,
                "XRD_STRUCTURE_REVIEW_REQUIRED: {}: {}",
                diagnostic.kind.code(),
                diagnostic.message
            );
        }
        let operation_sha256 = operation_hash(&parsed.operations)?;
        Ok(Self {
            operation_tag: tag.clone(),
            operation_sha256,
            source_sha256: format!("{:x}", Sha256::digest(text.as_bytes())),
            parsed,
            fixed_adp: BTreeMap::new(),
        })
    }

    pub fn structure(&self) -> &Structure {
        &self.parsed
    }

    pub fn operation_tag(&self) -> &str {
        &self.operation_tag
    }

    pub fn declared_names(&self) -> &SpaceGroupNames {
        &self.parsed.space_group
    }

    /// Hash of the actual parsed operations (including the origin), not a
    /// proof that labels match them, or that a different basis is inequivalent.
    /// The parser can normalize rounded translations. The source hash records
    /// the identical input separately.
    pub fn operation_sha256(&self) -> &str {
        &self.operation_sha256
    }

    pub fn source_sha256(&self) -> &str {
        &self.source_sha256
    }
}

// Conservative bounded screening; the CIF parser then confirms it actually
// consumed the listed operations. Text that resembles reserved tokens inside
// free text may be refused, rather than broadening the refinement input silently.
fn preflight(text: &str, fixed_adp_path: bool) -> Result<()> {
    ensure!(text.len() <= MAX_CIF_BYTES, "XRD_STRUCTURE_INPUT_LIMIT");
    let (mut blocks, mut operations) = (0, 0);
    for (count, token) in text.split_ascii_whitespace().enumerate() {
        ensure!(count < MAX_TOKENS, "XRD_STRUCTURE_INPUT_LIMIT");
        let token = token.to_ascii_lowercase();
        blocks += usize::from(token.starts_with("data_"));
        operations += usize::from(OPERATION_TAGS.contains(&token.as_str()));
        ensure!(
            fixed_adp_path || !token.replace('.', "_").starts_with("_atom_site_aniso"),
            "XRD_STRUCTURE_ANISOTROPIC_UNSUPPORTED"
        );
    }
    ensure!(blocks == 1, "XRD_STRUCTURE_SINGLE_BLOCK_REQUIRED");
    ensure!(operations != 0, "XRD_STRUCTURE_EXPLICIT_SYMMETRY_REQUIRED");
    ensure!(operations == 1, "XRD_STRUCTURE_MULTIPLE_SYMMETRY_COLUMNS");
    Ok(())
}

fn operation_hash(operations: &[SymOp]) -> Result<String> {
    let mut keys = operations
        .iter()
        .map(|op| {
            let mut key = [0; 12];
            for (dest, source) in key[..9].iter_mut().zip(op.rotation.iter().flatten()) {
                *dest = *source as i64 as u64;
            }
            for (dest, value) in key[9..].iter_mut().zip(op.translation) {
                ensure!(value.is_finite(), "XRD_STRUCTURE_OPERATION");
                let t = value.rem_euclid(1.);
                *dest = if t == 0. || t == 1. { 0 } else { t.to_bits() };
            }
            Ok(key)
        })
        .collect::<Result<Vec<_>>>()?;
    keys.sort_unstable();
    let mut digest = Sha256::new();
    digest.update(b"APIO-EXPLICIT-SYMMETRY-1\0");
    for key in keys {
        for value in key {
            digest.update(value.to_le_bytes());
        }
    }
    Ok(format!("{:x}", digest.finalize()))
}

mod site_motion;
pub use site_motion::SiteMotion;

mod candidate;
mod export_cif;
pub use candidate::{CandidateFactor, OccupantEdit, SiteEdit};

mod forward;
mod joint_fit;
pub(crate) use forward::structural_grid_sha256;
pub use forward::{
    BoundStructuralPhase, FixedProfileGeometry, FixedProfileRequest, SignedReflection,
};
pub use joint_fit::{
    JointCoordinate, JointPhase, JointStructureEstimate, JointStructureReport,
    JointStructureRequest, fit_joint_structure_v1,
};

mod collision;

mod coordinate_fit;
pub use coordinate_fit::{
    CoordinateFitReport, CoordinateFitRequest, CoordinateFitStatus, CoordinateParameter,
};
mod sensitivity;
pub use sensitivity::Sensitivity;

pub use coordinate_fit::StructuralFitRequest;
mod typed_fit;
pub use typed_fit::StructuralParameter;

#[cfg(test)]
mod catalog_tests;

mod catalog;
mod catalog_tail;
pub use catalog::{ReflectionCatalog, ReflectionCenter};
pub use catalog_tail::{CatalogTailAudit, CatalogTailRequest, CenterSupport, StandardizedTail};

mod fixed_adp;

mod adp_cif;
mod synthetic_spectrum;
pub use synthetic_spectrum::{
    SyntheticAngularLorentzian, SyntheticSpectrumLine, SyntheticSpectrumProfile,
    SyntheticSpectrumRequest,
};

use super::{ExplicitStructure, MAX_EXPANDED_ATOMS, MAX_SITES};
use crate::crystal::{
    Cell,
    adp::{UStar, coincident, rotate},
    factors::{ExpandedAtom, Factor, evaluate, evaluate_with_adp},
};
use anyhow::{Context, Result, ensure};
use cifmi::{Site, SymOp};

const PERIODIC_EQUIVALENCE: f64 = 1e-10;

#[derive(Clone, Debug)]
pub struct SiteEdit {
    pub site: usize,
    /// Relative offsets in the reviewed site's local basis, not absolute xyz.
    pub offsets: Option<Vec<f64>>,
    pub occupants: Vec<OccupantEdit>,
}

#[derive(Clone, Copy, Debug)]
pub struct OccupantEdit {
    pub index: usize,
    pub occupancy: Option<f64>,
    pub b_iso_a2: Option<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CandidateFactor {
    pub hkl: [i32; 3],
    pub q2: f64,
    pub real: f64,
    pub imag: f64,
    /// Raw |F|², no powder multiplicity or intensity corrections.
    pub intensity: f64,
}

pub(super) struct PreparedCandidate<'a> {
    pub(super) cell: Cell,
    atoms: Vec<ExpandedAtom<'a>>,
    tensors: Option<Vec<Option<UStar>>>,
}

impl PreparedCandidate<'_> {
    pub(super) fn evaluate(&self, hkls: &[[i32; 3]]) -> Result<Vec<Factor>> {
        match self.tensors.as_deref() {
            None => evaluate(self.cell, &self.atoms, hkls),
            Some(t) => evaluate_with_adp(self.cell, &self.atoms, hkls, Some(t)),
        }
        .map_err(|error| anyhow::anyhow!("XRD_STRUCTURE_FACTOR: {error:?}"))
    }

    pub(super) fn cell_mass_u(&self) -> Result<f64> {
        let mut mass = 0.;
        for atom in &self.atoms {
            let weight = crate::crystal::element_mass_u(atom.element)
                .with_context(|| format!("XRD_STRUCTURE_PHASE_MASS_ELEMENT: {}", atom.element))?;
            mass += atom.occupancy * weight;
        }
        ensure!(mass.is_normal() && mass > 0., "XRD_STRUCTURE_PHASE_MASS");
        Ok(mass)
    }
}

impl ExplicitStructure {
    /// Evaluate bounded changes to a reviewed structure in its original cell.
    /// No profile, scale, anomalous scattering, minimization, or file writes.
    pub fn evaluate_candidate(
        &self,
        source_sha256: &str,
        operation_sha256: &str,
        edits: &[SiteEdit],
        hkls: &[[i32; 3]],
    ) -> Result<Vec<CandidateFactor>> {
        Ok(self
            .compute_candidate(source_sha256, operation_sha256, edits, hkls)?
            .into_iter()
            .map(|f| CandidateFactor {
                hkl: f.hkl,
                q2: f.q2,
                real: f.real,
                imag: f.imag,
                intensity: f.intensity,
            })
            .collect())
    }

    pub(super) fn compute_candidate(
        &self,
        source_sha256: &str,
        operation_sha256: &str,
        edits: &[SiteEdit],
        hkls: &[[i32; 3]],
    ) -> Result<Vec<Factor>> {
        self.prepare_candidate(source_sha256, operation_sha256, edits)?
            .evaluate(hkls)
    }

    pub(super) fn prepare_candidate<'a>(
        &'a self,
        source_sha256: &str,
        operation_sha256: &str,
        edits: &[SiteEdit],
    ) -> Result<PreparedCandidate<'a>> {
        self.prepare_reviewed_candidate(source_sha256, operation_sha256, edits, |_, _, _| Ok(()))
    }

    /// The exporter must see the exact asymmetric sites used here, before
    /// symmetry expansion and filtering. Only return a result after all
    /// candidate checks (including inter-site collisions) succeed.
    pub(super) fn prepare_reviewed_candidate<'a>(
        &'a self,
        source_sha256: &str,
        operation_sha256: &str,
        edits: &[SiteEdit],
        mut visit: impl FnMut(usize, [f64; 3], &[ExpandedAtom<'a>]) -> Result<()>,
    ) -> Result<PreparedCandidate<'a>> {
        ensure!(
            source_sha256 == self.source_sha256() && operation_sha256 == self.operation_sha256(),
            "XRD_STRUCTURE_STALE"
        );
        ensure!(edits.len() <= MAX_SITES, "XRD_STRUCTURE_MODEL_LIMIT");
        let s = &self.parsed;
        let mut per_site = vec![None; s.sites.len()];
        for edit in edits {
            let slot = per_site
                .get_mut(edit.site)
                .context("XRD_STRUCTURE_SITE_INDEX")?;
            ensure!(slot.is_none(), "XRD_STRUCTURE_DUPLICATE_SITE");
            *slot = Some(edit);
        }
        let mut multiplicities = vec![0; s.sites.len()];
        for atom in &s.atoms {
            multiplicities[atom.site] += 1;
        }
        let cell = Cell {
            a: s.cell.a,
            b: s.cell.b,
            c: s.cell.c,
            alpha: s.cell.alpha,
            beta: s.cell.beta,
            gamma: s.cell.gamma,
        };
        let mut atoms = Vec::new();
        let mut centers = Vec::new();
        let mut tensors = (!self.fixed_adp.is_empty()).then(Vec::new);
        for (i, (site, edit)) in s.sites.iter().zip(per_site).enumerate() {
            let motion = self.site_motion(i)?;
            let zero = [0.; 3];
            let offsets = edit
                .and_then(|e| e.offsets.as_deref())
                .unwrap_or(&zero[..motion.basis().len()]);
            let position = motion.position_at(offsets)?;
            let fixed_u = if let [o] = site.occupants.as_slice() {
                self.fixed_adp.get(&o.label).copied()
            } else {
                None
            };
            let images = expand_orbit(&s.operations, position, fixed_u)?;
            ensure!(
                images.len() == multiplicities[i],
                "XRD_STRUCTURE_SITE_ORBIT_MISMATCH"
            );
            let occupants = edited_site(site, edit, fixed_u.is_some())?;
            visit(i, position, &occupants)?;
            let occupied = occupants.iter().filter(|a| a.occupancy > 0.).count();
            ensure!(
                images.len() * occupied <= MAX_EXPANDED_ATOMS - atoms.len(),
                "XRD_STRUCTURE_MODEL_LIMIT"
            );
            for image in images {
                if occupied > 0 {
                    centers.push(image.point);
                }
                for &a in occupants.iter().filter(|a| a.occupancy > 0.) {
                    atoms.push(ExpandedAtom {
                        fractional: image.point,
                        ..a
                    });
                    if let Some(table) = &mut tensors {
                        table.push(image.tensor);
                    }
                }
            }
        }
        ensure!(!atoms.is_empty(), "XRD_STRUCTURE_EMPTY_CANDIDATE");
        super::collision::reject_collisions(cell, &centers)?;
        Ok(PreparedCandidate {
            cell,
            atoms,
            tensors,
        })
    }
}

fn edited_site<'a>(
    site: &'a Site,
    edit: Option<&SiteEdit>,
    fixed_u: bool,
) -> Result<Vec<ExpandedAtom<'a>>> {
    let mut occupants = site
        .occupants
        .iter()
        .map(|o| {
            ensure!(
                o.oxidation == 0.,
                "XRD_STRUCTURE_IONIC_SCATTERING_UNSUPPORTED"
            );
            Ok(ExpandedAtom {
                element: o.element.symbol(),
                fractional: [0.; 3],
                occupancy: o.occupancy,
                b_iso_a2: o.b_iso,
            })
        })
        .collect::<Result<Vec<_>>>()?;
    let overrides = edit.map_or(&[] as &[OccupantEdit], |e| e.occupants.as_slice());
    ensure!(overrides.len() <= MAX_SITES, "XRD_STRUCTURE_MODEL_LIMIT");
    let mut seen = vec![false; occupants.len()];
    for change in overrides {
        let o = occupants
            .get_mut(change.index)
            .context("XRD_STRUCTURE_OCCUPANT_INDEX")?;
        ensure!(!seen[change.index], "XRD_STRUCTURE_DUPLICATE_OCCUPANT");
        seen[change.index] = true;
        if let Some(occ) = change.occupancy {
            o.occupancy = occ;
        }
        if let Some(b) = change.b_iso_a2 {
            ensure!(!fixed_u, "XRD_STRUCTURE_ADP_FIXED");
            o.b_iso_a2 = b;
        }
    }
    let mut total = 0.;
    for a in &occupants {
        ensure!((0. ..=1.).contains(&a.occupancy), "XRD_STRUCTURE_OCCUPANCY");
        ensure!(
            a.b_iso_a2.is_finite() && a.b_iso_a2 >= 0.,
            "XRD_STRUCTURE_DISPLACEMENT"
        );
        total += a.occupancy;
    }
    ensure!(total <= 1., "XRD_STRUCTURE_OCCUPANCY");
    Ok(occupants)
}

pub(super) struct OrbitImage {
    point: [f64; 3],
    tensor: Option<UStar>,
}

pub(super) fn expand_orbit(
    operations: &[SymOp],
    position: [f64; 3],
    tensor: Option<UStar>,
) -> Result<Vec<OrbitImage>> {
    let mut images: Vec<OrbitImage> = Vec::with_capacity(operations.len());
    for operation in operations {
        let point = operation.apply(position).map(|v| {
            let t = v.rem_euclid(1.);
            if t == 1. || t == 0. { 0. } else { t }
        });
        ensure!(
            point.iter().all(|v| v.is_finite()),
            "XRD_STRUCTURE_SITE_POSITION"
        );
        let image_tensor = tensor.map(|t| rotate(t, operation.rotation)).transpose()?;
        if let Some(previous) = images.iter().find(|prior| {
            prior.point.iter().zip(point).all(|(&x, y)| {
                let d = x - y;
                (d - d.round()).abs() <= PERIODIC_EQUIVALENCE
            })
        }) {
            if let Some((a, b)) = previous.tensor.zip(image_tensor) {
                ensure!(coincident(a, b), "XRD_STRUCTURE_ADP_STABILIZER");
            }
        } else {
            images.push(OrbitImage {
                point,
                tensor: image_tensor,
            });
        }
    }
    Ok(images)
}

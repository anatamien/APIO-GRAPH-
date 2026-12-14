use super::{CoordinateParameter, ExplicitStructure, OccupantEdit, SiteEdit};
use anyhow::{Context, Result, ensure};
use std::collections::{BTreeMap, BTreeSet};

/// All bounds are offsets from the imported model, not absolute values.
#[derive(Clone, Copy, Debug)]
pub enum StructuralParameter {
    Coordinate(CoordinateParameter),
    /// Positive offset transfers occupancy from one species to the other.
    /// The two-species site's total fraction stays fixed.
    OccupancyContrast {
        site: usize,
        from: usize,
        to: usize,
        lower: f64,
        upper: f64,
    },
    /// Add to one occupant's isotropic displacement B (in Å²).
    IsotropicDisplacement {
        site: usize,
        occupant: usize,
        lower: f64,
        upper: f64,
    },
}

impl StructuralParameter {
    pub(super) fn limits(self) -> [f64; 2] {
        match self {
            Self::Coordinate(p) => [p.lower, p.upper],
            Self::OccupancyContrast { lower, upper, .. }
            | Self::IsotropicDisplacement { lower, upper, .. } => [lower, upper],
        }
    }

    pub(super) fn span(self) -> f64 {
        let [lo, hi] = self.limits();
        hi - lo
    }

    pub(super) fn unit(self) -> &'static str {
        match self {
            Self::Coordinate(_) => "fractional",
            Self::OccupancyContrast { .. } => "site fraction",
            Self::IsotropicDisplacement { .. } => "A^2",
        }
    }

    pub(super) fn max_derivative_step(self) -> f64 {
        match self {
            Self::IsotropicDisplacement { .. } => 5e-3,
            _ => 5e-5,
        }
    }
}

enum Target {
    Coordinate {
        site: usize,
        direction: usize,
        dims: usize,
    },
    Contrast {
        site: usize,
        from: usize,
        to: usize,
        occupied_from: f64,
        total: f64,
    },
    Thermal {
        site: usize,
        occupant: usize,
        base: f64,
    },
}

pub(super) struct ParameterEdits {
    targets: Vec<Target>,
}
impl ParameterEdits {
    pub(super) fn prepare(
        s: &ExplicitStructure,
        parameters: &[StructuralParameter],
    ) -> Result<Self> {
        let mut targets = Vec::with_capacity(parameters.len());
        let mut coordinates = BTreeSet::new();
        let mut contrast_sites = BTreeSet::new();
        let mut thermal = BTreeSet::new();
        for &p in parameters {
            let [lo, hi] = p.limits();
            ensure!(
                lo.is_finite() && hi.is_finite() && p.span().is_finite() && p.span() >= 1e-4,
                "XRD_STRUCTURE_FIT_BOUNDS"
            );
            let target = match p {
                StructuralParameter::Coordinate(c) => {
                    let dims = s.site_motion(c.site)?.basis().len();
                    ensure!(lo >= -0.2 && hi <= 0.2, "XRD_COORDINATE_BOUNDS");
                    ensure!(
                        c.direction < dims && coordinates.insert((c.site, c.direction)),
                        "XRD_COORDINATE_DIRECTION"
                    );
                    Target::Coordinate {
                        site: c.site,
                        direction: c.direction,
                        dims,
                    }
                }
                StructuralParameter::OccupancyContrast { site, from, to, .. } => {
                    let atom = s
                        .structure()
                        .sites
                        .get(site)
                        .context("XRD_STRUCTURE_SITE_INDEX")?;
                    ensure!(
                        atom.occupants.len() == 2
                            && from != to
                            && from < 2
                            && to < 2
                            && contrast_sites.insert(site),
                        "XRD_STRUCTURE_OCCUPANCY_CONTRAST"
                    );
                    let occupied_from = atom.occupants[from].occupancy;
                    let occupied_to = atom.occupants[to].occupancy;
                    ensure!(
                        lo >= -occupied_to && hi <= occupied_from,
                        "XRD_STRUCTURE_OCCUPANCY_BOUNDS"
                    );
                    Target::Contrast {
                        site,
                        from,
                        to,
                        occupied_from,
                        total: occupied_from + occupied_to,
                    }
                }
                StructuralParameter::IsotropicDisplacement { site, occupant, .. } => {
                    let atom = s
                        .structure()
                        .sites
                        .get(site)
                        .context("XRD_STRUCTURE_SITE_INDEX")?;
                    let occ = atom
                        .occupants
                        .get(occupant)
                        .context("XRD_STRUCTURE_OCCUPANT_INDEX")?;
                    ensure!(
                        thermal.insert((site, occupant)),
                        "XRD_STRUCTURE_DUPLICATE_DISPLACEMENT"
                    );
                    ensure!(
                        !s.fixed_adp.contains_key(&occ.label),
                        "XRD_STRUCTURE_ADP_FIXED"
                    );
                    // Limited model-domain bound, not a universal bound on Biso.
                    ensure!(
                        occ.b_iso + lo >= 0. && occ.b_iso + hi <= 40.,
                        "XRD_STRUCTURE_DISPLACEMENT_BOUNDS"
                    );
                    Target::Thermal {
                        site,
                        occupant,
                        base: occ.b_iso,
                    }
                }
            };
            targets.push(target);
        }
        Ok(Self { targets })
    }

    pub(super) fn build(&self, values: &[f64]) -> Vec<SiteEdit> {
        let mut offsets = BTreeMap::new();
        let mut occupants = BTreeMap::<(usize, usize), OccupantEdit>::new();
        // Use the same candidate edit for occupancy and Biso of one species.
        // Separate parameter quantities can share the site and occupant.
        for (t, &x) in self.targets.iter().zip(values) {
            match *t {
                Target::Coordinate {
                    site,
                    direction,
                    dims,
                } => {
                    offsets.entry(site).or_insert_with(|| vec![0.; dims])[direction] = x;
                }
                Target::Contrast {
                    site,
                    from,
                    to,
                    occupied_from,
                    total,
                } => {
                    let remaining = occupied_from - x;
                    entry(&mut occupants, site, from).occupancy = Some(remaining);
                    entry(&mut occupants, site, to).occupancy = Some(total - remaining);
                }
                Target::Thermal {
                    site,
                    occupant,
                    base,
                } => entry(&mut occupants, site, occupant).b_iso_a2 = Some(base + x),
            }
        }
        let mut edits: BTreeMap<_, _> = offsets
            .into_iter()
            .map(|(site, offsets)| {
                (
                    site,
                    SiteEdit {
                        site,
                        offsets: Some(offsets),
                        occupants: vec![],
                    },
                )
            })
            .collect();
        for ((site, _), edit) in occupants {
            edits
                .entry(site)
                .or_insert_with(|| SiteEdit {
                    site,
                    offsets: None,
                    occupants: vec![],
                })
                .occupants
                .push(edit);
        }
        edits.into_values().collect()
    }
}

fn entry(
    occupants: &mut BTreeMap<(usize, usize), OccupantEdit>,
    site: usize,
    i: usize,
) -> &mut OccupantEdit {
    occupants.entry((site, i)).or_insert(OccupantEdit {
        index: i,
        occupancy: None,
        b_iso_a2: None,
    })
}

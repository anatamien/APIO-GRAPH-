use super::{ExplicitStructure, candidate::expand_orbit};
use crate::crystal::{Cell, adp::from_cif_u};
use anyhow::{Context, Result, ensure};
use std::collections::{BTreeMap, BTreeSet};

impl ExplicitStructure {
    /// Explicit second path for reviewed, fixed CIF anisotropic displacement.
    /// Input bytes and actual listed symmetry are hashed as-is, no rewriting.
    /// The original cell stays fixed. Tensor values are never fit parameters,
    /// and equivalent Biso is never used in their place.
    pub fn read_with_fixed_adp_v1(text: &str) -> Result<Self> {
        // Check the established size/token limits before a second parser.
        super::preflight(text, true)?;
        let tensors = super::adp_cif::read_u(text)?;
        ensure!(!tensors.is_empty(), "XRD_STRUCTURE_ADP_REQUIRED");
        let s = Self::read_explicit(text, true)?;
        super::adp_cif::check_labels(text, &s.parsed)?;
        s.with_fixed_adp(tensors)
    }

    pub fn fixed_anisotropic_count(&self) -> usize {
        self.fixed_adp.len()
    }

    pub(crate) fn has_fixed_adp(&self, label: &str) -> bool {
        self.fixed_adp.contains_key(label)
    }

    fn with_fixed_adp(mut self, raw: BTreeMap<String, [f64; 6]>) -> Result<Self> {
        let c = self.parsed.cell;
        let cell = Cell::from_values([c.a, c.b, c.c, c.alpha, c.beta, c.gamma]);
        let mut labels = BTreeSet::new();
        for site in &self.parsed.sites {
            for o in &site.occupants {
                ensure!(
                    labels.insert(o.label.as_str()),
                    "XRD_STRUCTURE_ADP_LABEL_DUPLICATE"
                );
                if let Some(u) = raw.get(&o.label) {
                    ensure!(site.occupants.len() == 1, "XRD_STRUCTURE_ADP_MIXED_SITE");
                    let fixed = from_cif_u(cell, *u)
                        .with_context(|| format!("XRD_STRUCTURE_ADP_ATOM: {}", o.label))?;
                    expand_orbit(&self.parsed.operations, site.position, Some(fixed))?;
                    self.fixed_adp.insert(o.label.clone(), fixed);
                }
            }
        }
        ensure!(
            self.fixed_adp.len() == raw.len(),
            "XRD_STRUCTURE_ADP_UNMATCHED_LABEL"
        );
        Ok(self)
    }
}

//! Byte-preserving export of a deliberately small, explicit CIF 1.1 subset.
//! Never infer settings, repair data, regenerate metadata or touch a file.
use super::typed_fit::ParameterEdits;
use super::{
    CoordinateFitReport, CoordinateFitStatus, ExplicitStructure, MAX_CIF_BYTES, SiteEdit,
    StructuralFitRequest,
};
use anyhow::{Context, Result, ensure};
use cifmi::{Site, SymOp};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;

const UNSUPPORTED: &str = "XRD_STRUCTURE_EXPORT_UNSUPPORTED";
const DIFFERENT: &str = "XRD_STRUCTURE_EXPORT_ROUNDTRIP";

impl ExplicitStructure {
    /// Recompute a scalar fixed-profile fit and return its report with a
    /// reviewed single-site CIF copy. Only a stable local estimate can be
    /// exported, not an uncertainty or a claim of global identification.
    /// Same CIF and edit restrictions as [`Self::export_reviewed_cif_v1`].
    pub fn fit_and_export_cif_v1(
        &self,
        text: &str,
        request: StructuralFitRequest<'_>,
    ) -> Result<(CoordinateFitReport, String)> {
        ensure!(self.fixed_adp.is_empty(), UNSUPPORTED);
        let parameters = request.parameters;
        let source = request.profile.source_sha256;
        let operations = request.profile.operation_sha256;
        let report = self.fit_structure_v1(request)?;
        let values = report
            .offsets
            .as_deref()
            .filter(|v| {
                report.status == CoordinateFitStatus::SupportedLocal
                    && report.sensitivity_stable
                    && report.sensitivity.is_some()
                    && report.projected_rank == parameters.len()
                    && v.len() == parameters.len()
                    && v.iter().all(|u| u.is_finite())
            })
            .context("XRD_STRUCTURE_EXPORT_UNSUPPORTED_FIT")?;
        // Use the solver's mapping, including repeated site indices,
        // symmetry-allowed basis vectors and occupancy-transfer direction.
        let edits = ParameterEdits::prepare(self, parameters)?.build(values);
        let cif = self.export_reviewed_cif_v1(text, source, operations, &edits)?;
        Ok((report, cif))
    }

    /// Return a copy of the exact reviewed CIF, optionally editing **one** site
    /// in its reviewed motion basis. A two-species site must keep its total.
    /// No B edits, atom removal, SU, restraints, names of settings, comments
    /// or extra data items. Requires explicit cell and neutral atom rows with
    /// scalar B and occupancy. This is a model snapshot, not a refinement report.
    ///
    /// Scope: ASCII data_ block, lengths a/b/c then angles alpha/beta/gamma;
    /// two loops in either order. Listed signed axes (optional +1/2, no
    /// spaces) and contiguous site rows: label, symbol, fractional x/y/z
    /// in [0,1), occupancy, B_iso_or_equiv. Simple unsigned decimals and
    /// alphanumeric labels only (<=32 characters). No implicit defaults.
    pub fn export_reviewed_cif_v1(
        &self,
        text: &str,
        source_sha256: &str,
        operation_sha256: &str,
        edits: &[SiteEdit],
    ) -> Result<String> {
        self.export_scaled_cif_v1(text, source_sha256, operation_sha256, edits, 1.)
    }

    /// Internal pilot only: a uniform edge change preserves cell ratios and
    /// symmetry. Reopen the result and verify the exact target model.
    pub(crate) fn export_scaled_cif_v1(
        &self,
        text: &str,
        source_sha256: &str,
        operation_sha256: &str,
        edits: &[SiteEdit],
        dilation: f64,
    ) -> Result<String> {
        ensure!((0.98..=1.02).contains(&dilation), UNSUPPORTED);
        ensure!(text.len() <= MAX_CIF_BYTES, "XRD_STRUCTURE_INPUT_LIMIT");
        ensure!(
            format!("{:x}", Sha256::digest(text)) == self.source_sha256()
                && source_sha256 == self.source_sha256()
                && operation_sha256 == self.operation_sha256(),
            "XRD_STRUCTURE_STALE"
        );
        ensure!(
            self.fixed_adp.is_empty()
                && self.parsed.diagnostics.is_empty()
                && edits.len() <= 1
                && edits
                    .iter()
                    .all(|e| e.occupants.len() <= 2
                        && e.occupants.iter().all(|o| o.b_iso_a2.is_none())),
            UNSUPPORTED
        );

        let mut sites = self.parsed.sites.clone();
        self.prepare_reviewed_candidate(
            source_sha256,
            operation_sha256,
            edits,
            |i, point, occupants| {
                let edit = edits.first().filter(|e| e.site == i);
                let site = &mut sites[i];
                if edit.is_some_and(|e| e.offsets.is_some()) {
                    site.position = point;
                } else {
                    ensure!(
                        site.position.map(f64::to_bits) == point.map(f64::to_bits),
                        UNSUPPORTED
                    );
                }
                for (j, (o, atom)) in site.occupants.iter_mut().zip(occupants).enumerate() {
                    if edit.is_some_and(|e| {
                        e.occupants
                            .iter()
                            .any(|c| c.index == j && c.occupancy.is_some())
                    }) {
                        o.occupancy = atom.occupancy;
                    } else {
                        ensure!(
                            o.occupancy.to_bits() == atom.occupancy.to_bits(),
                            UNSUPPORTED
                        );
                    }
                }
                Ok(())
            },
        )?;
        let mut cell = self.parsed.cell;
        cell.a *= dilation;
        cell.b *= dilation;
        cell.c *= dilation;
        let out = self.rewrite(text, &sites, [cell.a, cell.b, cell.c])?;
        ensure!(
            !edits.is_empty() || dilation != 1. || out == text,
            DIFFERENT
        );
        let reopened = Self::read(&out).context(DIFFERENT)?;
        let r = &reopened.parsed;
        ensure!(
            r.diagnostics.is_empty()
                && r.sites == sites
                && r.name == self.parsed.name
                && r.cell == cell
                && r.operations == self.parsed.operations
                && reopened.operation_sha256() == operation_sha256
                && reopened.operation_tag() == self.operation_tag(),
            DIFFERENT
        );
        reopened
            .prepare_candidate(reopened.source_sha256(), operation_sha256, &[])
            .context(DIFFERENT)?;
        Ok(out)
    }

    fn rewrite(&self, text: &str, sites: &[Site], edges: [f64; 3]) -> Result<String> {
        valid_lines(text)?;
        let mut w = CopyWords {
            tail: text,
            out: String::with_capacity(text.len()),
        };
        let block = w.take()?.strip_prefix("data_").context(UNSUPPORTED)?;
        ensure!(
            !block.is_empty()
                && block.len() <= 75
                && block == self.parsed.name
                && block
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b)),
            UNSUPPORTED
        );
        let c = self.parsed.cell;
        for (tag, value, target) in [
            ("_cell_length_a", c.a, edges[0]),
            ("_cell_length_b", c.b, edges[1]),
            ("_cell_length_c", c.c, edges[2]),
            ("_cell_angle_alpha", c.alpha, c.alpha),
            ("_cell_angle_beta", c.beta, c.beta),
            ("_cell_angle_gamma", c.gamma, c.gamma),
        ] {
            w.expect(tag)?;
            w.number(value, target)?;
        }
        let mut atoms = false;
        let mut symmetry = false;
        for _ in 0..2 {
            w.expect("loop_")?;
            let first = w.take()?;
            if !symmetry && first.eq_ignore_ascii_case(self.operation_tag()) {
                for op in &self.parsed.operations {
                    check_operation(w.take()?, op)?;
                }
                symmetry = true;
            } else {
                ensure!(
                    !atoms && first.eq_ignore_ascii_case("_atom_site_label"),
                    UNSUPPORTED
                );
                for tag in [
                    "_atom_site_type_symbol",
                    "_atom_site_fract_x",
                    "_atom_site_fract_y",
                    "_atom_site_fract_z",
                    "_atom_site_occupancy",
                    "_atom_site_b_iso_or_equiv",
                ] {
                    w.expect(tag)?;
                }
                w.rows(&self.parsed.sites, sites)?;
                atoms = true;
            }
        }
        ensure!(
            atoms && symmetry && w.tail.trim_ascii().is_empty(),
            UNSUPPORTED
        );
        w.out.push_str(w.tail);
        valid_lines(&w.out)?;
        Ok(w.out)
    }
}

// IUCr CIF 1.1 syntax sections 22-30. Refuse quotes/free text except for the
// operation loop. An arbitrary token (including a comment) can never be
// copied as an unexamined extra field.
fn valid_lines(text: &str) -> Result<()> {
    ensure!(text.len() <= MAX_CIF_BYTES, "XRD_STRUCTURE_INPUT_LIMIT");
    ensure!(
        text.bytes()
            .all(|b| matches!(b, b' '..=b'~' | b'\r' | b'\n' | b'\t'))
            && text.lines().all(|s| s.len() <= 2048 && !s.contains('\r')),
        UNSUPPORTED
    );
    Ok(())
}

fn check_operation(raw: &str, expected: &SymOp) -> Result<()> {
    // Whitespace-free signed axes, with optional half translations only.
    // In particular, do not re-emit rounded translations that the parser
    // may have snapped to a different crystallographic fraction.
    let op = raw
        .strip_prefix('\'')
        .and_then(|s| s.strip_suffix('\''))
        .unwrap_or(raw);
    for term in op.split(',') {
        let term = term.strip_prefix('-').unwrap_or(term);
        let axis = term.strip_suffix("+1/2").unwrap_or(term);
        ensure!(matches!(axis, "x" | "y" | "z"), UNSUPPORTED);
    }
    ensure!(SymOp::parse(op).is_ok_and(|v| v == *expected), UNSUPPORTED);
    Ok(())
}

// The grammar has no multiline or embedded whitespace values. Consume
// and copy each word, including its original leading whitespace.
struct CopyWords<'a> {
    tail: &'a str,
    out: String,
}
impl<'a> CopyWords<'a> {
    fn take(&mut self) -> Result<&'a str> {
        let word = self
            .tail
            .split_ascii_whitespace()
            .next()
            .context(UNSUPPORTED)?;
        let used = self.tail.len() - self.tail.trim_ascii_start().len() + word.len();
        self.out.push_str(&self.tail[..used]);
        self.tail = &self.tail[used..];
        Ok(word)
    }
    fn expect(&mut self, expected: &str) -> Result<()> {
        ensure!(self.take()?.eq_ignore_ascii_case(expected), UNSUPPORTED);
        Ok(())
    }
    fn number(&mut self, old: f64, new: f64) -> Result<()> {
        let token = self.take()?;
        ensure!(
            token.len() <= 32
                && token.bytes().all(|c| c.is_ascii_digit() || c == b'.')
                && token
                    .parse::<f64>()
                    .is_ok_and(|v| v.is_finite() && v.to_bits() == old.to_bits()),
            UNSUPPORTED
        );
        if old != new {
            let decimal = new.to_string();
            ensure!(decimal.len() <= 32, UNSUPPORTED);
            self.out.truncate(self.out.len() - token.len());
            self.out.push_str(&decimal);
        }
        Ok(())
    }
    fn rows(&mut self, original: &[Site], target: &[Site]) -> Result<()> {
        let mut names = BTreeSet::new();
        for (a, b) in original.iter().zip(target) {
            ensure!(
                (1..=2).contains(&a.occupants.len())
                    && a.position
                        .iter()
                        .chain(&b.position)
                        .all(|x| (0. ..1.).contains(x)),
                UNSUPPORTED
            );
            if a.occupants.len() == 2 {
                let total = |s: &Site| s.occupants[0].occupancy + s.occupants[1].occupancy;
                ensure!(total(a) == total(b), UNSUPPORTED);
            }
            // Same order, species and exact original position, not merely
            // symmetry-related or merged rows carrying the same label.
            for (prev, next) in a.occupants.iter().zip(&b.occupants) {
                let label = self.take()?;
                ensure!(
                    label.len() <= 32
                        && label.as_bytes()[0].is_ascii_alphabetic()
                        && label.bytes().all(|c| c.is_ascii_alphanumeric())
                        && names.insert(label.to_ascii_lowercase())
                        && label == prev.label
                        && self.take()? == prev.element.symbol()
                        && next.occupancy > 0.,
                    UNSUPPORTED
                );
                for (old, new) in a.position.into_iter().zip(b.position) {
                    self.number(old, new)?;
                }
                self.number(prev.occupancy, next.occupancy)?;
                self.number(prev.b_iso, prev.b_iso)?;
            }
        }
        Ok(())
    }
}

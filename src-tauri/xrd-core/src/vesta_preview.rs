//! Explicit, in-memory preview only. Neither strict reading nor fitting calls this.
//! v1 accepts only the VESTA export layout with a single listed-operation column.
//! A proposed copy is returned only after it passes the normal strict CIF reader.
use crate::structure_input::{ExplicitStructure, MAX_CIF_BYTES, MAX_OPERATIONS};
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

const TAG: &str = "_space_group_symop_operation_xyz";
// Bound the audit trail too: at most 192 pairs of short, ASCII-only operations.
const MAX_ROW_BYTES: usize = 96;

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    version: u32,
    cif: String,
}

#[derive(Serialize)]
struct Change {
    line: usize,            // 1-based line in the original text
    operation_index: usize, // 0-based row in the listed operation loop
    source: String,         // original contents between the single quotes
    target: String,
    replacements: usize,
}

#[derive(Serialize)]
pub(crate) struct Report {
    version: u32,
    method: &'static str,
    source_sha256: String, // original, NOT the source for a subsequent inspection
    normalized_sha256: String,
    operation_tag: String,
    operation_sha256: String,
    operation_count: usize,
    replacement_count: usize,
    changes: Vec<Change>,
    normalized_cif: String,
}

/// Recognize exactly three signed axes in x,y,z order. Only an explicit
/// positive half shift may carry the stray lowercase suffix. Never rewrite
/// a substring of a different fraction, exponent, variable or expression.
fn parse_row(value: &str, line: usize, operation_index: usize) -> Result<Option<Change>> {
    let (source, tail) = value
        .strip_prefix('\'')
        .and_then(|s| s.split_once('\''))
        .context("XRD_VESTA_OPERATION_SHAPE")?;
    ensure!(
        source.len() <= MAX_ROW_BYTES
            && (tail.is_empty()
                || tail.starts_with([' ', '\t'])
                    && tail.trim_start_matches([' ', '\t']).starts_with('#')),
        "XRD_VESTA_OPERATION_SHAPE"
    );
    let mut terms = source.split(',');
    let mut replacements = 0;
    for axis in ['x', 'y', 'z'] {
        let term = terms
            .next()
            .context("XRD_VESTA_OPERATION_SHAPE")?
            .trim_matches(' ');
        let signed = term.strip_prefix('-').unwrap_or(term);
        match signed.strip_prefix(axis) {
            Some("" | "+1/2") => {}
            Some("+1/2t") => replacements += 1,
            _ => bail!("XRD_VESTA_OPERATION_SHAPE"),
        }
    }
    ensure!(terms.next().is_none(), "XRD_VESTA_OPERATION_SHAPE");
    Ok((replacements > 0).then(|| Change {
        line,
        operation_index,
        source: source.into(),
        target: source.replace("+1/2t", "+1/2"),
        replacements,
    }))
}

fn copy_with_changes(text: &str) -> Result<(String, Vec<Change>, usize)> {
    ensure!(text.len() <= MAX_CIF_BYTES, "XRD_STRUCTURE_INPUT_LIMIT");
    let mut copy = String::with_capacity(text.len());
    let mut changes = Vec::new();
    let (mut header, mut after_loop, mut in_rows) = (false, false, false);
    let mut rows = 0;
    for (i, raw) in text.split_inclusive('\n').enumerate() {
        let line = raw
            .strip_suffix("\r\n")
            .or_else(|| raw.strip_suffix('\n'))
            .unwrap_or(raw);
        let body = line.trim_start_matches([' ', '\t']);
        let value = body.trim_end_matches([' ', '\t']);
        // This is a layout recognizer, not a second CIF parser. Refuse contexts
        // where a quoted text field or sub-block might mimic a symmetry loop.
        ensure!(
            !line.contains('\r') && !line.starts_with(';') && !value.starts_with("#\\#CIF_2.0"),
            "XRD_VESTA_LAYOUT"
        );
        if value.is_empty() || value.starts_with('#') {
            copy.push_str(raw);
            continue;
        }
        let first = value
            .split_ascii_whitespace()
            .next()
            .context("XRD_VESTA_LAYOUT")?;
        if !header {
            ensure!(
                first.starts_with("data_VESTA_") && first.len() > "data_VESTA_".len(),
                "XRD_VESTA_SOURCE"
            );
            header = true;
        }
        let prefix = first.get(..5).unwrap_or_default();
        ensure!(
            !prefix.eq_ignore_ascii_case("save_") && !first.eq_ignore_ascii_case("global_"),
            "XRD_VESTA_LAYOUT"
        );
        if value.eq_ignore_ascii_case(TAG) {
            ensure!(after_loop && rows == 0, "XRD_VESTA_LAYOUT");
            in_rows = true;
        } else if first.starts_with('_')
            || first.eq_ignore_ascii_case("loop_")
            || first.eq_ignore_ascii_case("stop_")
            || prefix.eq_ignore_ascii_case("data_")
        {
            in_rows = false;
        } else if in_rows {
            ensure!(rows < MAX_OPERATIONS, "XRD_VESTA_OPERATION_LIMIT");
            let change = parse_row(value, i + 1, rows)?;
            rows += 1;
            if let Some(change) = change {
                // Splice only inside the quotes. Preserve indentation, trailing
                // comments, CRLF/LF, and the absence of a terminal newline.
                let start = line.len() - body.len() + 1;
                copy.push_str(&raw[..start]);
                copy.push_str(&change.target);
                copy.push_str(&raw[start + change.source.len()..]);
                changes.push(change);
                continue;
            }
        }
        after_loop = value.eq_ignore_ascii_case("loop_");
        copy.push_str(raw);
    }
    ensure!(!changes.is_empty(), "XRD_VESTA_PATTERN_REQUIRED");
    Ok((copy, changes, rows))
}

pub(crate) fn preview(request: Request) -> Result<Report> {
    ensure!(request.version == 1, "XRD_VESTA_VERSION");
    let (normalized_cif, changes, operation_count) = copy_with_changes(&request.cif)?;
    // Reject a no-op, or a marker outside the operation actually rejected by
    // the reader. Other strict failures are never a reason to repair a CIF.
    match ExplicitStructure::read(&request.cif) {
        Ok(_) => bail!("XRD_VESTA_PATTERN_REQUIRED"),
        Err(error) => {
            let reason = error.root_cause().to_string();
            if error.to_string() != "XRD_STRUCTURE_CIF"
                || !reason.contains(TAG)
                || !reason.contains("+1/2t")
            {
                return Err(error);
            }
        }
    }
    // cifmi checks closure under composition and the cell metric. The strict
    // reader also rejects duplicates, inferred settings and ambiguous sites.
    let parsed = ExplicitStructure::read(&normalized_cif)?;
    ensure!(
        parsed.operation_tag().eq_ignore_ascii_case(TAG)
            && parsed.structure().operations.len() == operation_count,
        "XRD_VESTA_OPERATION_MISMATCH"
    );
    Ok(Report {
        version: 1,
        method: "vesta-half-translation-v1",
        source_sha256: format!("{:x}", Sha256::digest(request.cif.as_bytes())),
        normalized_sha256: parsed.source_sha256().into(),
        operation_tag: parsed.operation_tag().into(),
        operation_sha256: parsed.operation_sha256().into(),
        operation_count,
        replacement_count: changes.iter().map(|c| c.replacements).sum(),
        changes,
        normalized_cif,
    })
}

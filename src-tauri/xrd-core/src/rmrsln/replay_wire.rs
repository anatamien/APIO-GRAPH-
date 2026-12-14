//! APRV is an explicit, read-only archive replay, not an APRM import or fit.
//! LE u32 version, branch byte count, archive byte count, then 64 ASCII hex
//! digits, an ASCII branch id, and exactly the original archive bytes.
use super::{MAX_ARCHIVE, replay_preview::preview_v1};
use anyhow::{Result, anyhow, ensure};
use serde::Serialize;
use std::io::Read;

pub(crate) const MAGIC: &[u8; 4] = b"APRV";
const VERSION: u32 = 1;
const SHA_LEN: usize = 64;
const HEADER: usize = 12 + SHA_LEN;
const FRAME: &str = "RMRS_REPLAY_FRAME";
const BRANCH: &str = "RMRS_REPLAY_BRANCH";
const HASH: &str = "RMRS_REPLAY_SHA256";

fn lengths(branch_len: usize, archive_len: usize) -> Result<()> {
    ensure!((1..=512).contains(&branch_len), BRANCH);
    ensure!(
        (1..=MAX_ARCHIVE).contains(&archive_len),
        "RMRS_REPLAY_LIMIT"
    );
    Ok(())
}

fn identity(branch: &str, hash: &str) -> Result<()> {
    ensure!(
        branch.split('/').all(|segment| !segment.is_empty()
            && (segment == "0" || !segment.starts_with('0'))
            && segment.bytes().all(|c| c.is_ascii_digit())),
        BRANCH
    );
    ensure!(
        hash.len() == SHA_LEN
            && hash
                .bytes()
                .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c)),
        HASH
    );
    Ok(())
}

/// Construct a single bounded request. The worker rechecks all fields and
/// verifies the digest against the received bytes before parsing the archive.
pub fn frame_v1(bytes: &[u8], branch: &str, expected_sha256: &str) -> Result<Vec<u8>> {
    lengths(branch.len(), bytes.len())?;
    identity(branch, expected_sha256)?;
    let mut frame = Vec::with_capacity(MAGIC.len() + HEADER + branch.len() + bytes.len());
    frame.extend_from_slice(MAGIC);
    frame.extend_from_slice(&VERSION.to_le_bytes());
    frame.extend_from_slice(&(branch.len() as u32).to_le_bytes());
    frame.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
    frame.extend_from_slice(expected_sha256.as_bytes());
    frame.extend_from_slice(branch.as_bytes());
    frame.extend_from_slice(bytes);
    Ok(frame)
}

// Explicit output fields: never return the source archive, paths, branch
// labels, settings, raw observations, sigma, or arbitrary archive metadata.
#[derive(Serialize)]
struct Response {
    version: u32,
    method: &'static str,
    archive_sha256: String,
    branch_id: String,
    request_sha256: String,
    x_deg: Vec<f64>,
    archived_peaks: Vec<f64>,
    projected: Vec<f64>,
    weighted_rel_pct: f64,
    max_abs_error: f64,
    max_point_index: usize,
    points: usize,
    rows: usize,
    negative_eta_rows: usize,
    out_of_domain_eta_rows: usize,
    zero_area_rows: usize,
    outside_grid_rows: usize,
    negative_points: usize,
    negative_line_terms: usize,
}

// Keep the line protocol independent of ZIP/XML diagnostics and source text.
fn code_only(error: anyhow::Error) -> anyhow::Error {
    let message = error.to_string();
    let code = message.split(':').next().unwrap_or_default();
    if (code.starts_with("RMRS_") || code.starts_with("XRD_ARCHIVE_REPLAY_"))
        && code.len() <= 64
        && code.bytes().all(|c| c.is_ascii_uppercase() || c == b'_')
    {
        anyhow!("{code}")
    } else {
        anyhow!("RMRS_REPLAY_INVALID")
    }
}

/// Read the body after the APRV prefix. Validate lengths before allocation,
/// require EOF, and never retry a refusal as an import or a calculation.
pub(crate) fn read_response(mut input: impl Read) -> Result<Vec<u8>> {
    let mut header = [0; HEADER];
    input.read_exact(&mut header).map_err(|_| anyhow!(FRAME))?;
    let version = u32::from_le_bytes(header[..4].try_into()?);
    ensure!(version == VERSION, "RMRS_REPLAY_VERSION");
    let branch_len = u32::from_le_bytes(header[4..8].try_into()?) as usize;
    let archive_len = u32::from_le_bytes(header[8..12].try_into()?) as usize;
    lengths(branch_len, archive_len)?;
    let hash = std::str::from_utf8(&header[12..]).map_err(|_| anyhow!(HASH))?;
    let mut id = vec![0; branch_len];
    input.read_exact(&mut id).map_err(|_| anyhow!(FRAME))?;
    let branch = std::str::from_utf8(&id).map_err(|_| anyhow!(BRANCH))?;
    identity(branch, hash)?;
    let mut archive = vec![0; archive_len];
    input.read_exact(&mut archive).map_err(|_| anyhow!(FRAME))?;
    ensure!(
        input.read(&mut [0]).map_err(|_| anyhow!(FRAME))? == 0,
        FRAME
    );
    let preview = preview_v1(&archive, branch, hash).map_err(code_only)?;
    let report = preview.replay;
    Ok(serde_json::to_vec(&Response {
        version,
        method: report.method,
        archive_sha256: preview.archive_sha256,
        branch_id: preview.branch_id,
        request_sha256: report.request_sha256,
        x_deg: preview.x_deg,
        archived_peaks: preview.archived_peaks,
        projected: report.projected,
        weighted_rel_pct: report.weighted_rel_pct,
        max_abs_error: report.max_abs_error,
        max_point_index: report.max_point_index,
        points: report.points,
        rows: report.rows,
        negative_eta_rows: report.negative_eta_rows,
        out_of_domain_eta_rows: report.out_of_domain_eta_rows,
        zero_area_rows: report.zero_area_rows,
        outside_grid_rows: report.outside_grid_rows,
        negative_points: report.negative_points,
        negative_line_terms: report.negative_line_terms,
    })?)
}

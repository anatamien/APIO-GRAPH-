//! Bind a read-only archive replay to an exact archive and selected branch.
//! The archived reference is not the measured signal and no fit is performed.
use super::{MAX_ARCHIVE, read, replay_input::extract};
use crate::archive_replay::{Report, Request, StoredReflection, replay_stored_v1};
use anyhow::{Context, Result, ensure};
use sha2::{Digest, Sha256};

#[derive(Debug)]
pub struct Preview {
    pub archive_sha256: String,
    pub branch_id: String,
    pub x_deg: Vec<f64>,
    pub archived_peaks: Vec<f64>,
    pub replay: Report,
}

/// Compare the archived peaks against a fixed, signed archival replay.
/// Observations and their uncertainties are not recalculated or altered.
pub fn preview_v1(bytes: &[u8], branch_id: &str, expected_archive_sha256: &str) -> Result<Preview> {
    ensure!(bytes.len() <= MAX_ARCHIVE, "RMRS_LIMIT");
    ensure!(
        expected_archive_sha256.len() == 64
            && format!("{:x}", Sha256::digest(bytes)) == expected_archive_sha256,
        "RMRS_REPLAY_STALE"
    );
    let package = read(bytes, Some(branch_id))?;
    let branch = package.selected.context("RMRS_REPLAY_BRANCH")?;
    ensure!(
        package.archive_sha256 == expected_archive_sha256 && branch.id == branch_id,
        "RMRS_REPLAY_STALE"
    );
    let input = extract(&branch)?;
    let rows = input
        .phases
        .iter()
        .flat_map(|phase| &phase.rows)
        .map(|r| StoredReflection {
            location_deg: r.location_deg,
            d_a: r.d_a,
            fwhm_deg: r.fwhm_deg,
            asymmetry: r.asymmetry,
            eta_low: r.eta_low,
            eta_high: r.eta_high,
            intensity_obs: r.intensity_obs,
        })
        .collect::<Vec<_>>();
    let replay = replay_stored_v1(Request {
        x_deg: input.x_deg,
        sigma: input.sigma,
        target: input.target,
        lambda1_a: input.lambda1_a,
        lambda2_a: input.lambda2_a,
        ka2_over_ka1: input.ka2_over_ka1,
        t0_deg: input.t0_deg,
        rows: &rows,
    })?;
    let x_deg = input.x_deg.to_vec();
    let archived_peaks = input.target.to_vec();
    Ok(Preview {
        archive_sha256: package.archive_sha256,
        branch_id: branch.id,
        x_deg,
        archived_peaks,
        replay,
    })
}

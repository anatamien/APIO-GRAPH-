//! Save only the validated worker result from the live export session.
use super::{Status, XrdStore};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    path::Path,
    sync::{Arc, Mutex},
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Output {
    version: u32,
    method: String,
    fit: Fit,
    output_sha256: String,
    cif: String,
}

#[derive(Deserialize)]
struct Fit {
    source_sha256: String,
    request_sha256: String,
    operation_sha256: String,
}

pub(super) struct Ticket {
    id: String,
    origin: Arc<Mutex<Status>>,
    output: Output,
}

impl Drop for Ticket {
    fn drop(&mut self) {
        if let Ok(mut state) = self.origin.lock() {
            state.cif_save_pending = false;
        }
    }
}

#[derive(Serialize)]
pub struct Receipt {
    pub(super) source_sha256: String,
    pub(super) output_sha256: String,
    pub(super) fit_request_sha256: String,
}

fn sha256_is_hex(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

impl XrdStore {
    pub(super) fn begin_cif_save(&self, id: &str, fit_sha: &str) -> Result<Ticket, String> {
        if !sha256_is_hex(fit_sha) {
            return Err("XRD_STRUCTURE_FIT_STALE".into());
        }
        let store = self.0.lock().map_err(|_| "XRD_LOCK")?;
        let job = store
            .job
            .as_ref()
            .filter(|j| j.id == id)
            .ok_or("XRD_SESSION_MISSING")?;
        if !job.cif_export {
            return Err("XRD_CIF_SAVE_WRONG_JOB".into());
        }
        let mut state = job.state.lock().map_err(|_| "XRD_LOCK")?;
        if state.status != "done" {
            return Err("XRD_NOT_READY".into());
        }
        if state.cif_save_pending {
            return Err("XRD_CIF_SAVE_PENDING".into());
        }
        let raw = state.result.as_ref().ok_or("XRD_RESULT_TAKEN")?;
        if raw.len() > 512 * 1024 {
            return Err("XRD_CIF_SAVE_INVALID".into());
        }
        let output: Output = serde_json::from_slice(raw).map_err(|_| "XRD_CIF_SAVE_INVALID")?;
        if output.fit.request_sha256 != fit_sha {
            return Err("XRD_STRUCTURE_FIT_STALE".into());
        }
        if output.version != 1
            || output.method != "fixed-profile-structure-fit-cif-v1"
            || !sha256_is_hex(&output.fit.source_sha256)
            || !sha256_is_hex(&output.fit.operation_sha256)
            || output.cif.is_empty()
            || output.cif.len() > 128 * 1024
            || format!("{:x}", Sha256::digest(&output.cif)) != output.output_sha256
        {
            return Err("XRD_CIF_SAVE_INVALID".into());
        }
        state.cif_save_pending = true;
        Ok(Ticket {
            id: id.into(),
            origin: job.state.clone(),
            output,
        })
    }

    pub(super) fn finish_cif_save(&self, ticket: Ticket, path: &Path) -> Result<Receipt, String> {
        let store = self.0.lock().map_err(|_| "XRD_LOCK")?;
        let job = store
            .job
            .as_ref()
            .filter(|j| j.id == ticket.id && Arc::ptr_eq(&j.state, &ticket.origin))
            .ok_or("XRD_SESSION_MISSING")?;
        let state = job.state.lock().map_err(|_| "XRD_LOCK")?;
        if state.status != "done" || !state.cif_save_pending || state.result.is_none() {
            return Err("XRD_NOT_READY".into());
        }
        crate::storage::atomic_write_new_cif(path, ticket.output.cif.as_bytes())
            .map_err(crate::storage::file_error)?;
        Ok(Receipt {
            source_sha256: ticket.output.fit.source_sha256.clone(),
            output_sha256: ticket.output.output_sha256.clone(),
            fit_request_sha256: ticket.output.fit.request_sha256.clone(),
        })
    }
}

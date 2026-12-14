//! Explicit archive-only comparison. Never receive a path or a renderer-made
//! projection, and never retry a refusal as an import or fit.
use super::{main_window, XrdStore};
use apio_xrd::rmrsln::{replay_wire::frame_v1, MAX_ARCHIVE};
use tauri::{http::HeaderMap, State, WebviewWindow};

struct Start {
    id: String,
    branch: String,
    archive_sha256: String,
}

impl Start {
    fn from_headers(headers: &HeaderMap) -> Result<Self, String> {
        let one = |key: &'static str, limit: usize, code: &'static str| -> Result<String, String> {
            let mut values = headers.get_all(key).iter();
            let text = values.next().and_then(|v| v.to_str().ok()).ok_or(code)?;
            if values.next().is_some() || text.is_empty() || text.len() > limit {
                return Err(code.into());
            }
            Ok(text.to_owned())
        };
        if headers.get_all("x-apio-transfer").iter().nth(1).is_some() {
            return Err("FILE_INVALID_TRANSFER".into());
        }
        Ok(Self {
            id: one("x-apio-request", 128, "XRD_REQUEST_ID")?,
            branch: one("x-apio-branch", 512, "RMRS_REPLAY_BRANCH")?,
            archive_sha256: one("x-apio-archive-sha256", 64, "RMRS_REPLAY_SHA256")?,
        })
    }

    fn submit(self, store: &XrdStore, bytes: &[u8]) -> Result<(), String> {
        let frame =
            frame_v1(bytes, &self.branch, &self.archive_sha256).map_err(|e| e.to_string())?;
        store.start_bytes(self.id, frame)
    }
}

#[tauri::command]
pub async fn xrd_start_archive_preview_v1(
    window: WebviewWindow,
    store: State<'_, XrdStore>,
    access: State<'_, crate::commands::FileAccess>,
    request: tauri::ipc::Request<'_>,
) -> Result<(), String> {
    main_window(&window)?;
    let start = Start::from_headers(request.headers())?;
    let bytes =
        crate::commands::request_bytes_limit(&request, &access, MAX_ARCHIVE as u64)?.into_owned();
    let store = store.inner().clone();
    tauri::async_runtime::spawn_blocking(move || start.submit(&store, &bytes))
        .await
        .map_err(|_| "XRD_TASK_FAILED")?
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::xrd::tests::ready;
    use sha2::{Digest, Sha256};
    use tauri::http::HeaderMap;

    fn headers(id: &str, branch: &str, hash: &str) -> HeaderMap {
        let mut headers = HeaderMap::new();
        headers.insert("x-apio-request", id.parse().unwrap());
        headers.insert("x-apio-branch", branch.parse().unwrap());
        headers.insert("x-apio-archive-sha256", hash.parse().unwrap());
        headers
    }

    #[test]
    fn preview_requires_one_bounded_explicit_request_branch_and_digest() {
        let hash = "b".repeat(64);
        let good = headers("id", "0/1", &hash);
        for (key, max) in [
            ("x-apio-request", 128),
            ("x-apio-branch", 512),
            ("x-apio-archive-sha256", 64),
        ] {
            let mut bad = good.clone();
            bad.remove(key);
            assert!(Start::from_headers(&bad).is_err());
            bad.insert(key, "".parse().unwrap());
            assert!(Start::from_headers(&bad).is_err());
            bad.insert(key, "9".repeat(max + 1).parse().unwrap());
            assert!(Start::from_headers(&bad).is_err());
            let mut bad = good.clone();
            bad.append(key, good.get(key).unwrap().clone());
            assert!(Start::from_headers(&bad).is_err());
        }
        let mut bad = good;
        bad.append("x-apio-transfer", "1".parse().unwrap());
        bad.append("x-apio-transfer", "2".parse().unwrap());
        assert!(Start::from_headers(&bad).is_err());
    }

    #[test]
    fn preview_refuses_invalid_frames_and_early_cancel_before_launch() {
        let store = XrdStore::default();
        let hash = "b".repeat(64);
        let submit = |id: &str, branch: &str, hash: &str| {
            Start::from_headers(&headers(id, branch, hash))?.submit(&store, &[1, 2, 3])
        };
        assert_eq!(
            submit("id", "0//1", &hash).unwrap_err(),
            "RMRS_REPLAY_BRANCH"
        );
        assert_eq!(
            submit("id", "0/1", &"F".repeat(64)).unwrap_err(),
            "RMRS_REPLAY_SHA256"
        );
        assert_eq!(
            submit("bad/id", "0/1", &hash).unwrap_err(),
            "XRD_REQUEST_ID"
        );
        store.cancel("cancelled").unwrap();
        assert_eq!(
            submit("cancelled", "0/1", &hash).unwrap_err(),
            "XRD_CANCELLED"
        );
        assert!(store.0.lock().unwrap().job.is_none());
    }

    #[test]
    #[ignore = "requires APIO_XRD_WORKER_EXE and two authorized APIO_REPLAY_ARCHIVE_A/B fixtures"]
    fn real_worker_preview_preserves_the_original_grid_and_releases_the_owned_session() {
        assert!(std::env::var_os("APIO_XRD_WORKER_EXE").is_some());
        let store = XrdStore::default();
        for (name, branch, rows, error) in [
            (
                "APIO_REPLAY_ARCHIVE_A",
                "0/1/7",
                581,
                1.795_652_833_517_331_6,
            ),
            ("APIO_REPLAY_ARCHIVE_B", "0/1/19", 870, 4.029_571_030_000_75),
        ] {
            let path = std::env::var_os(name).expect("authorized local archive");
            let bytes = std::fs::read(&path).unwrap();
            let hash = format!("{:x}", Sha256::digest(&bytes));
            let submit = |id: &str, digest: &str| {
                Start::from_headers(&headers(id, branch, digest))?.submit(&store, &bytes)
            };

            submit("stale", &"0".repeat(64)).unwrap();
            assert_eq!(ready(&store), "error");
            {
                let guard = store.0.lock().unwrap();
                let state = guard.job.as_ref().unwrap().state.lock().unwrap();
                assert_eq!(state.error.as_deref(), Some("RMRS_REPLAY_STALE"));
                assert!(state.result.is_none());
            }
            store.cancel("stale").unwrap();

            submit("preview", &hash).unwrap();
            assert_eq!(submit("parallel", &hash).unwrap_err(), "XRD_BUSY");
            assert_eq!(ready(&store), "done");
            assert!(store.take_renderer_result("other").is_err());
            assert!(store.begin_cif_save("preview", &hash).is_err());
            let raw = String::from_utf8(store.take_renderer_result("preview").unwrap()).unwrap();
            assert!(store.take_renderer_result("preview").is_err());
            let result: serde_json::Value = serde_json::from_str(&raw).unwrap();
            assert_eq!(result["version"], 1);
            assert_eq!(result["method"], apio_xrd::archive_replay::METHOD);
            assert_eq!(result["branch_id"], branch);
            assert_eq!(result["archive_sha256"], hash);
            assert_eq!(result["points"], 5275);
            assert_eq!(result["rows"], rows);
            assert!((result["weighted_rel_pct"].as_f64().unwrap() - error).abs() < 2e-10);
            let expected =
                apio_xrd::rmrsln::replay_preview::preview_v1(&bytes, branch, &hash).unwrap();
            assert_eq!(result["request_sha256"], expected.replay.request_sha256);
            for (key, data) in [
                ("x_deg", expected.x_deg),
                ("archived_peaks", expected.archived_peaks),
                ("projected", expected.replay.projected),
            ] {
                let exact = serde_json::to_string(&data).unwrap();
                assert!(raw.contains(&format!("\"{key}\":{exact}")));
            }
            assert_eq!(result["negative_points"], expected.replay.negative_points);
            assert_eq!(
                result["negative_line_terms"],
                expected.replay.negative_line_terms
            );
            assert_eq!(
                result["out_of_domain_eta_rows"],
                expected.replay.out_of_domain_eta_rows
            );
            store.cancel("preview").unwrap();

            submit("cancel", &hash).unwrap();
            let child = store.0.lock().unwrap().job.as_ref().unwrap().child.clone();
            store.cancel("cancel").unwrap();
            assert!(child.lock().unwrap().try_wait().unwrap().is_some());
            assert!(store.0.lock().unwrap().job.is_none());
            assert!(std::fs::read(path).unwrap() == bytes);
        }
    }
}

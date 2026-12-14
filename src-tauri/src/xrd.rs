//! One bounded, disposable process per calculation. Killing it cancels all work.
pub(crate) mod archive_preview;
mod cif_save;

use serde::Serialize;
use std::{
    collections::HashSet,
    io::{BufRead, BufReader, Read, Write},
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tauri::{State, WebviewWindow};
#[derive(Default, Clone)]
pub struct XrdStore(Arc<Mutex<Store>>);
#[derive(Default)]
struct Store {
    job: Option<Job>,
    cancelled: HashSet<String>,
}
struct Job {
    id: String,
    cif_export: Option<&'static str>,
    child: Arc<Mutex<Child>>,
    state: Arc<Mutex<Status>>,
    started: Instant,
}
struct Status {
    status: &'static str,
    stage: String,
    error: Option<String>,
    result: Option<Vec<u8>>,
    cif_save_pending: bool,
}
#[derive(Serialize)]
pub struct Poll {
    status: &'static str,
    stage: String,
    error: Option<String>,
}
impl Drop for Job {
    fn drop(&mut self) {
        if let Ok(mut child) = self.child.lock() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}
fn failure(state: &Arc<Mutex<Status>>, message: String) {
    if let Ok(mut s) = state.lock() {
        if s.status == "running" {
            s.status = "error";
            s.error = Some(message);
        }
    }
}
impl XrdStore {
    fn start(&self, id: String, request: apio_xrd::WorkerRequest) -> Result<(), String> {
        if let apio_xrd::WorkerRequest::Fit { request: r } = &request {
            apio_xrd::validate(r).map_err(|e| e.to_string())?;
        }
        if let apio_xrd::WorkerRequest::CalibrateWidths { request: r } = &request {
            apio_xrd::calibration::validate(r).map_err(|e| e.to_string())?;
        }
        let cif_export = match &request {
            apio_xrd::WorkerRequest::ExportStructureFitCifV1 { .. } => {
                Some("fixed-profile-structure-fit-cif-v1")
            }
            apio_xrd::WorkerRequest::ExportJointStructureCifV1 { .. } => {
                Some("joint-structure-fit-cif-v1")
            }
            _ => None,
        };
        let bytes = serde_json::to_vec(&request).map_err(|_| "XRD_REQUEST_INVALID")?;
        if bytes.len() > apio_xrd::MAX_INPUT {
            return Err("XRD_REQUEST_TOO_LARGE".into());
        }
        self.start_worker(id, bytes, cif_export)
    }
    fn start_bytes(&self, id: String, bytes: Vec<u8>) -> Result<(), String> {
        self.start_worker(id, bytes, None)
    }
    fn start_worker(
        &self,
        id: String,
        bytes: Vec<u8>,
        cif_export: Option<&'static str>,
    ) -> Result<(), String> {
        if id.is_empty()
            || id.len() > 128
            || !id
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"-_".contains(&c))
        {
            return Err("XRD_REQUEST_ID".into());
        }
        let mut store = self.0.lock().map_err(|_| "XRD_LOCK")?;
        if store.cancelled.remove(&id) {
            return Err("XRD_CANCELLED".into());
        }
        if store.job.is_some() {
            return Err("XRD_BUSY".into());
        }
        let executable = std::env::current_exe().map_err(|_| "XRD_EXECUTABLE")?;
        #[cfg(test)]
        let executable = std::env::var_os("APIO_XRD_WORKER_EXE")
            .map(std::path::PathBuf::from)
            .unwrap_or(executable);
        let mut command = Command::new(executable);
        command
            .arg("--apio-xrd-worker")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x08000000);
        }
        let mut child = command.spawn().map_err(|_| "XRD_START_FAILED")?;
        let mut input = child.stdin.take().ok_or("XRD_START_FAILED")?;
        let output = child.stdout.take().ok_or("XRD_START_FAILED")?;
        let child = Arc::new(Mutex::new(child));
        let state = Arc::new(Mutex::new(Status {
            status: "running",
            stage: "starting".into(),
            error: None,
            result: None,
            cif_save_pending: false,
        }));
        let writer_state = state.clone();
        let writer_child = child.clone();
        std::thread::spawn(move || {
            if input.write_all(&bytes).is_err() {
                failure(&writer_state, "XRD_INPUT_FAILED".into());
                if let Ok(mut c) = writer_child.lock() {
                    let _ = c.kill();
                }
            }
        });
        let reader_state = state.clone();
        let reader_child = child.clone();
        std::thread::spawn(move || {
            let mut reader = BufReader::new(output);
            let mut remaining = apio_xrd::MAX_OUTPUT + 65536;
            loop {
                let mut line = Vec::new();
                let read = reader
                    .by_ref()
                    .take(remaining as u64 + 1)
                    .read_until(b'\n', &mut line);
                match read {
                    Ok(0) => break,
                    Ok(n) if n <= remaining => remaining -= n,
                    _ => {
                        failure(&reader_state, "XRD_RESULT_TOO_LARGE".into());
                        if let Ok(mut c) = reader_child.lock() {
                            let _ = c.kill();
                        }
                        return;
                    }
                }
                if line.first() == Some(&b'P') && line.len() < 100 {
                    if let Ok(mut s) = reader_state.lock() {
                        s.stage = String::from_utf8_lossy(&line[1..]).trim().to_owned();
                    }
                } else if line.first() == Some(&b'R') {
                    if let Ok(mut s) = reader_state.lock() {
                        s.result = Some(line[1..].to_vec());
                    }
                } else if line.first() == Some(&b'E') {
                    failure(
                        &reader_state,
                        String::from_utf8_lossy(&line[1..line.len().min(4097)])
                            .trim()
                            .to_owned(),
                    );
                } else {
                    failure(&reader_state, "XRD_PROTOCOL".into());
                }
            }
            let success = reader_child
                .lock()
                .ok()
                .and_then(|mut c| c.wait().ok())
                .is_some_and(|s| s.success());
            if let Ok(mut s) = reader_state.lock() {
                if s.status == "running" {
                    if success && s.result.is_some() {
                        s.status = "done";
                        s.stage = "done".into()
                    } else {
                        s.status = "error";
                        s.error = Some("XRD_WORKER_FAILED".into())
                    }
                }
            }
        });
        store.job = Some(Job {
            id,
            cif_export,
            child,
            state,
            started: Instant::now(),
        });
        Ok(())
    }
    fn cancel(&self, id: &str) -> Result<(), String> {
        let job = {
            let mut store = self.0.lock().map_err(|_| "XRD_LOCK")?;
            if store.job.as_ref().is_some_and(|j| j.id == id) {
                store.job.take()
            } else {
                if store.cancelled.len() >= 128 {
                    store.cancelled.clear()
                }
                store.cancelled.insert(id.into());
                None
            }
        };
        drop(job);
        Ok(())
    }
}
fn main_window(window: &WebviewWindow) -> Result<(), String> {
    if window.label() == "main" {
        Ok(())
    } else {
        Err("WINDOW_NOT_ALLOWED".into())
    }
}
#[tauri::command]
pub async fn xrd_start_archive(
    window: WebviewWindow,
    store: State<'_, XrdStore>,
    access: State<'_, crate::commands::FileAccess>,
    request: tauri::ipc::Request<'_>,
) -> Result<(), String> {
    main_window(&window)?;
    let header = |key| {
        request
            .headers()
            .get(key)
            .and_then(|v| v.to_str().ok())
            .map(str::to_owned)
    };
    let id = header("x-apio-request").ok_or("XRD_REQUEST_ID")?;
    let branch = header("x-apio-branch").filter(|s| !s.is_empty());
    let bytes = crate::commands::request_bytes_limit(
        &request,
        &access,
        apio_xrd::rmrsln::MAX_ARCHIVE as u64,
    )?
    .into_owned();
    let store = store.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let frame =
            apio_xrd::rmrsln::frame(&bytes, branch.as_deref()).map_err(|e| e.to_string())?;
        store.start_bytes(id, frame)
    })
    .await
    .map_err(|_| "XRD_TASK_FAILED")?
}
#[tauri::command]
pub async fn xrd_start(
    window: WebviewWindow,
    store: State<'_, XrdStore>,
    request_id: String,
    request: apio_xrd::WorkerRequest,
) -> Result<(), String> {
    main_window(&window)?;
    let store = store.inner().clone();
    tauri::async_runtime::spawn_blocking(move || store.start(request_id, request))
        .await
        .map_err(|_| "XRD_TASK_FAILED")?
}
#[tauri::command]
pub fn xrd_poll(
    window: WebviewWindow,
    store: State<'_, XrdStore>,
    request_id: String,
) -> Result<Poll, String> {
    main_window(&window)?;
    let store = store.0.lock().map_err(|_| "XRD_LOCK")?;
    let job = store
        .job
        .as_ref()
        .filter(|j| j.id == request_id)
        .ok_or("XRD_SESSION_MISSING")?;
    if job.started.elapsed() > Duration::from_secs(900) {
        if let Ok(mut child) = job.child.lock() {
            let _ = child.kill();
        }
        failure(&job.state, "XRD_TIMEOUT".into());
    }
    let s = job.state.lock().map_err(|_| "XRD_LOCK")?;
    Ok(Poll {
        status: s.status,
        stage: s.stage.clone(),
        error: s.error.clone(),
    })
}
impl XrdStore {
    fn take_renderer_result(&self, request_id: &str) -> Result<Vec<u8>, String> {
        let mut store = self.0.lock().map_err(|_| "XRD_LOCK")?;
        let job = store
            .job
            .as_mut()
            .filter(|j| j.id == request_id)
            .ok_or("XRD_SESSION_MISSING")?;
        if job.cif_export.is_some() {
            return Err("XRD_CIF_SAVE_ONLY".into());
        }
        let mut state = job.state.lock().map_err(|_| "XRD_LOCK")?;
        if state.status != "done" {
            return Err("XRD_NOT_READY".into());
        }
        state.result.take().ok_or_else(|| "XRD_RESULT_TAKEN".into())
    }
}

#[tauri::command]
pub fn xrd_result(
    window: WebviewWindow,
    store: State<'_, XrdStore>,
    request_id: String,
) -> Result<tauri::ipc::Response, String> {
    main_window(&window)?;
    let bytes = store.take_renderer_result(&request_id)?;
    Ok(tauri::ipc::Response::new(bytes))
}
/// Save an owned, completed, reviewed export through a native choice of
/// destination. The renderer cannot supply bytes or a filesystem path.
#[tauri::command]
pub async fn xrd_save_cif_copy(
    window: WebviewWindow,
    store: State<'_, XrdStore>,
    request_id: String,
    fit_request_sha256: String,
) -> Result<Option<cif_save::Receipt>, String> {
    use tauri_plugin_dialog::DialogExt;

    main_window(&window)?;
    let store = store.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let ticket = store.begin_cif_save(&request_id, &fit_request_sha256)?;
        let chosen = window
            .dialog()
            .file()
            .set_parent(&window)
            .add_filter("Crystallographic Information File", &["cif"])
            .set_file_name("refined-structure.cif")
            .blocking_save_file();
        let Some(chosen) = chosen else {
            return Ok(None);
        };
        let path = chosen.into_path().map_err(crate::storage::file_error)?;
        store.finish_cif_save(ticket, &path).map(Some)
    })
    .await
    .map_err(|_| "XRD_TASK_FAILED")?
}

#[tauri::command]
pub fn xrd_cancel(
    window: WebviewWindow,
    store: State<'_, XrdStore>,
    request_id: String,
) -> Result<(), String> {
    main_window(&window)?;
    store.cancel(&request_id)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn request(valid: bool) -> apio_xrd::WorkerRequest {
        let mut text = if valid {
            "Lambda1=1.5406\n".to_owned()
        } else {
            String::new()
        };
        for i in 0..100 {
            text.push_str(&format!("{} 20\n", 10. + i as f64 * 0.1));
        }
        apio_xrd::WorkerRequest::Read {
            name: "synthetic.txt".into(),
            bytes: text.into_bytes(),
        }
    }
    pub(super) fn ready(store: &XrdStore) -> &'static str {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            let status = store
                .0
                .lock()
                .unwrap()
                .job
                .as_ref()
                .unwrap()
                .state
                .lock()
                .unwrap()
                .status;
            if status != "running" {
                return status;
            }
            assert!(Instant::now() < deadline, "native worker timeout");
            std::thread::sleep(Duration::from_millis(10));
        }
    }
    #[test]
    #[ignore = "requires APIO_XRD_WORKER_EXE and local APIO_RMRS_FIXTURE"]
    fn real_worker_binary_archive_uses_the_owned_bounded_session() {
        let path = std::env::var_os("APIO_RMRS_FIXTURE").expect("local archive fixture");
        let bytes = std::fs::read(path).unwrap();
        let store = XrdStore::default();
        store
            .start_bytes(
                "archive".into(),
                apio_xrd::rmrsln::frame(&bytes, None).unwrap(),
            )
            .unwrap();
        assert_eq!(ready(&store), "done");
        {
            let guard = store.0.lock().unwrap();
            let state = guard.job.as_ref().unwrap().state.lock().unwrap();
            let result: serde_json::Value =
                serde_json::from_slice(state.result.as_ref().unwrap()).unwrap();
            assert!(!result["branches"].as_array().unwrap().is_empty());
            assert!(result["selected"].is_null());
        }
        store.cancel("archive").unwrap();
        assert!(store.0.lock().unwrap().job.is_none());
    }
    #[test]
    #[ignore = "requires APIO_XRD_WORKER_EXE pointing to the built desktop executable"]
    fn real_worker_reads_bytes_and_releases_a_bounded_session() {
        assert!(std::env::var_os("APIO_XRD_WORKER_EXE").is_some());
        let store = XrdStore::default();
        store.start("read".into(), request(true)).unwrap();
        assert_eq!(ready(&store), "done");
        assert!(
            store
                .start("other".into(), request(true))
                .unwrap_err()
                .contains("BUSY")
        );
        {
            let state = store.0.lock().unwrap();
            let job = state.job.as_ref().unwrap();
            let result = job.state.lock().unwrap();
            let v: serde_json::Value =
                serde_json::from_slice(result.result.as_ref().unwrap()).unwrap();
            assert_eq!(v[0]["x"].as_array().unwrap().len(), 100);
        }
        store.cancel("read").unwrap();
        assert!(store.0.lock().unwrap().job.is_none());
    }
    #[test]
    #[ignore = "requires APIO_XRD_WORKER_EXE pointing to the built desktop executable"]
    fn real_worker_error_never_exposes_a_partial_result() {
        assert!(std::env::var_os("APIO_XRD_WORKER_EXE").is_some());
        let store = XrdStore::default();
        store.start("bad".into(), request(false)).unwrap();
        assert_eq!(ready(&store), "error");
        let locked = store.0.lock().unwrap();
        let status = locked.job.as_ref().unwrap().state.lock().unwrap();
        assert!(status.result.is_none());
        assert!(status.error.as_ref().unwrap().contains("wavelength"));
    }
    #[test]
    #[ignore = "requires APIO_XRD_WORKER_EXE pointing to the built numerical or desktop executable"]
    fn real_worker_masked_and_voigt_fit_retains_exact_observations_through_both_json_hops() {
        use apio_xrd::{
            CifInput, FitRequest, Settings, WorkerRequest, refinement::RefinementRecipe,
        };
        for profile in [
            None,
            Some(apio_xrd::profile::ProfileModel::Voigt),
            Some(apio_xrd::profile::ProfileModel::SplitVoigt),
            Some(apio_xrd::profile::ProfileModel::FcjVoigt),
        ] {
            let x: Vec<_> = (0..401).map(|i| 10. + i as f64 * 0.05).collect();
            let mut y: Vec<_> = x
                .iter()
                .map(|x| 50. + 300. * (-((x - 17.72) / 0.18).powi(2)).exp())
                .collect();
            y[0] = -0.;
            let request = WorkerRequest::Fit {
                request: FitRequest {
                    x: x.clone(),
                    y: y.clone(),
                    weights: None,
                    phases: vec![CifInput {
                        id: "reference".into(),
                        name: "Synthetic cubic".into(),
                        text: include_str!("../xrd-core/tests/fixtures/simple-cubic.cif").into(),
                    }],
                    settings: Settings {
                        radiation_lines: None,
                        profile_model: profile,
                        fcj_geometry: (profile == Some(apio_xrd::profile::ProfileModel::FcjVoigt))
                            .then_some(apio_xrd::fcj::Geometry {
                                model: apio_xrd::fcj::GeometryModel::ParallelRectangular,
                                radius_mm: 200.00000000000003,
                                sample_height_mm: 4.000000000000001,
                                detector_height_mm: 2.0000000000000004,
                            }),
                        min_angle: 10.,
                        max_angle: 30.,
                        wavelength: 1.5406,
                        wavelength2: None,
                        ratio: 0.,
                        background_step: 3.,
                        background_flex: 1.,
                        cell_range: 0.04,
                        zero_range: 0.15,
                        layered: false,
                        instrument: profile.map(|_| [0., 0., 0.04]),
                        wpd: false,
                        decomposition: None,
                        anchors: None,
                        excluded_ranges: if profile.is_some() {
                            Vec::new()
                        } else {
                            vec![[20., 21.]]
                        },
                    },
                    refinement: Some(RefinementRecipe::default()),
                },
            };
            // Tauri decodes a JSON Value before the broker serializes the typed request.
            let typed = serde_json::from_value(serde_json::to_value(request).unwrap()).unwrap();
            let store = XrdStore::default();
            store.start("precise".into(), typed).unwrap();
            assert_eq!(ready(&store), "done");
            {
                let locked = store.0.lock().unwrap();
                let state = locked.job.as_ref().unwrap().state.lock().unwrap();
                let text = std::str::from_utf8(state.result.as_ref().unwrap()).unwrap();
                if profile == Some(apio_xrd::profile::ProfileModel::FcjVoigt) {
                    assert!(text.contains("FCJ: L = 200.00000000000003 mm; 2S = 4.000000000000001 mm; 2H = 2.0000000000000004 mm."));
                }
                let vector = |key: &str| {
                    text.split_once(&format!("\"{key}\":["))
                        .unwrap()
                        .1
                        .split_once(']')
                        .unwrap()
                        .0
                        .split(',')
                        .map(|s| s.parse::<f64>().unwrap())
                        .collect::<Vec<_>>()
                };
                assert_eq!(vector("x"), x);
                let observed = vector("observed");
                assert_eq!(observed, y);
                assert_eq!(observed[0].to_bits(), y[0].to_bits());
            }
            store.cancel("precise").unwrap();
        }
    }
    #[test]
    #[ignore = "requires APIO_XRD_WORKER_EXE pointing to the built numerical or desktop executable"]
    fn real_worker_calibration_retains_precise_request_and_numeric_record() {
        let fixture: serde_json::Value = serde_json::from_str(include_str!(
            "../../tests/fixtures/xrd-calibration-result.json"
        ))
        .unwrap();
        let mut request: apio_xrd::calibration::CalibrationRequest =
            serde_json::from_value(fixture["request"].clone()).unwrap();
        request.observations[0].value = 0.020000000000000004;
        let expected = serde_json::to_string(&request).unwrap();
        let wire =
            serde_json::to_value(apio_xrd::WorkerRequest::CalibrateWidths { request }).unwrap();
        assert!(wire["request"]["observations"][0]["value"].is_string());
        let typed = serde_json::from_value(wire).unwrap();
        let store = XrdStore::default();
        store.start("calibration".into(), typed).unwrap();
        assert_eq!(ready(&store), "done");
        {
            let locked = store.0.lock().unwrap();
            let state = locked.job.as_ref().unwrap().state.lock().unwrap();
            let text = std::str::from_utf8(state.result.as_ref().unwrap()).unwrap();
            assert!(text.contains(&format!("\"request\":{expected}")));
            let result: serde_json::Value = serde_json::from_str(text).unwrap();
            assert_eq!(result["method"], "gaussian-caglioti-v1");
            assert!(
                result["coefficients"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .all(|v| v.is_number())
            );
        }
        store.cancel("calibration").unwrap();
    }
    fn synthetic_broadening_request() -> (serde_json::Value, serde_json::Value) {
        use serde_json::{Value, json};
        let references: Value = serde_json::from_str(include_str!(
            "../../tests/fixtures/calibration-profile-references.json"
        ))
        .unwrap();
        let case = &references["known_sigma_squared_width_case"];
        let mut rows: Vec<_> = case["rows"].as_array().unwrap().iter().collect();
        rows.sort_by(|a, b| {
            a["angle_deg"]
                .as_f64()
                .unwrap()
                .total_cmp(&b["angle_deg"].as_f64().unwrap())
        });
        let observations: Vec<_> = rows
            .iter()
            .map(|r| {
                json!({"id":r["id"], "angle":r["angle_deg"].to_string(),
                    "value":r["value"].to_string(), "sigma":r["sigma"].to_string()})
            })
            .collect();
        let holdout_ids: Vec<_> = rows
            .iter()
            .filter(|r| r["holdout"] == true)
            .map(|r| &r["id"])
            .collect();
        let reference: Vec<_> = case["reference_coefficients_deg2"]
            .as_array()
            .unwrap()
            .iter()
            .map(Value::to_string)
            .collect();
        let calibration = json!({
            "version":1,"observations":observations,"squared_input":case["squared_input"],
            "holdout_ids":holdout_ids,"reference":reference,
            "standard":"Independent synthetic peaks","reference_source":"SciPy and mpmath",
            "instrument":"Hypothetical fixed instrument","conditions":"Synthetic fixed optics",
            "specimen_assumption":"specified","wavelength":"1.5406",
            "geometry":"bragg-brentano-symmetric","tolerance":"0.05"
        });
        let record =
            apio_xrd::calibration::calibrate(serde_json::from_value(calibration.clone()).unwrap())
                .unwrap();
        assert!(record.validation.passed);

        let raw: Value = serde_json::from_str(include_str!(
            "../../tests/fixtures/broadening-raw-reference.json"
        ))
        .unwrap();
        let offsets = raw["offsets_deg"].as_array().unwrap();
        let mut x = Vec::new();
        let mut intensity = Vec::new();
        let mut peaks = Vec::new();
        for (i, center) in raw["centers_deg"].as_array().unwrap().iter().enumerate() {
            let start = x.len();
            let center = center.as_f64().unwrap();
            x.extend(
                offsets
                    .iter()
                    .map(|d| (center + d.as_f64().unwrap()).to_string()),
            );
            let row = raw["profiles"][i].as_array().unwrap();
            assert_eq!(row.len(), offsets.len());
            intensity.extend(row.iter().map(Value::to_string));
            peaks.push(
                json!({"center_deg":center.to_string(),"range_deg":[x[start],x.last().unwrap()]}),
            );
        }
        let wire = json!({"action":"estimate-broadening-v1","request":{
            "version":1,"x_deg":x,"intensity":intensity,"sigma":vec![raw["sigma"].to_string();x.len()],
            "peaks":peaks,"held_out":raw["holdout_indices"],"phase_id":"synthetic-phase",
            "reviewed_isolated":true,"geometry":calibration["geometry"],
            "instrument":calibration["instrument"],"conditions":calibration["conditions"],
            "wavelengths_a":[calibration["wavelength"]],"zero_bound_deg":"0.15",
            "calibration_source_sha256":record.source_sha256,"calibration":calibration
        }});
        (wire, raw)
    }

    #[test]
    #[ignore = "requires APIO_XRD_WORKER_EXE with estimate-broadening-v1"]
    fn real_broadening_cancels_and_replays_precise_profiles() {
        use serde_json::Value;
        assert!(std::env::var_os("APIO_XRD_WORKER_EXE").is_some());
        let (wire, raw) = synthetic_broadening_request();
        // Enter through the same typed deserialization and reserialization as Tauri.
        let make = || serde_json::from_value::<apio_xrd::WorkerRequest>(wire.clone()).unwrap();
        let store = XrdStore::default();
        store.start("cancel-broadening".into(), make()).unwrap();
        let child = store.0.lock().unwrap().job.as_ref().unwrap().child.clone();
        store.cancel("cancel-broadening").unwrap();
        assert!(store.0.lock().unwrap().job.is_none());
        assert!(child.lock().unwrap().try_wait().unwrap().is_some());

        let run = |id: &str| {
            store.start(id.into(), make()).unwrap();
            let status = ready(&store);
            let result: Value = {
                let locked = store.0.lock().unwrap();
                let state = locked.job.as_ref().unwrap().state.lock().unwrap();
                assert_eq!(status, "done", "{:?}", state.error);
                serde_json::from_slice(state.result.as_ref().unwrap()).unwrap()
            };
            store.cancel(id).unwrap();
            assert_eq!(result["version"], 1);
            assert_eq!(result["engine_version"], "apio-xrd-broadening-1");
            assert_eq!(result["method"], "lorentzian-size-strain-v1");
            assert_eq!(result["phase_id"], "synthetic-phase");
            assert_eq!(
                result["calibration_source_sha256"],
                wire["request"]["calibration_source_sha256"]
            );
            let hash = result["source_sha256"].as_str().unwrap();
            assert_eq!(hash.len(), 64);
            assert!(
                hash.bytes()
                    .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
            );
            assert_eq!(
                result["peaks"].as_array().unwrap().len(),
                raw["centers_deg"].as_array().unwrap().len()
            );
            assert_eq!(result["held_out"], raw["holdout_indices"]);
            assert_eq!(result["size"]["kind"], "interior");
            assert_eq!(result["strain"]["kind"], "interior");
            let size = result["size"]["angstrom"].as_f64().unwrap();
            let strain = result["strain"]["value"].as_f64().unwrap();
            assert!((size - raw["expected_size_a"].as_f64().unwrap()).abs() < 0.02);
            assert!((strain - raw["expected_strain"].as_f64().unwrap()).abs() < 5e-8);
            result
        };
        let first = run("broadening");
        let replay = run("replay-broadening");
        for key in [
            "source_sha256",
            "calibration_source_sha256",
            "size",
            "strain",
        ] {
            assert_eq!(first[key], replay[key], "{key}");
        }
    }

    #[test]
    #[ignore = "requires APIO_XRD_WORKER_EXE and synthetic broad APIO_STRUCTURE_WORKER_FIXTURE"]
    fn real_structure_worker_cancels_and_replays_the_typed_request() {
        use apio_xrd::WorkerRequest;
        use serde_json::Value;

        assert!(std::env::var_os("APIO_XRD_WORKER_EXE").is_some());
        let path =
            std::env::var_os("APIO_STRUCTURE_WORKER_FIXTURE").expect("synthetic C/O fixture");
        let mut wire: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        assert_eq!(wire["action"], "fit-structure-v1");
        // Exercise the same Value -> typed request -> broker serialization as Tauri.
        let typed = |v: &Value| serde_json::from_value::<WorkerRequest>(v.clone()).unwrap();
        let store = XrdStore::default();
        store
            .start("cancel-structure".into(), typed(&wire))
            .unwrap();
        let child = store.0.lock().unwrap().job.as_ref().unwrap().child.clone();
        assert!(child.lock().unwrap().try_wait().unwrap().is_none());
        store.cancel("cancel-structure").unwrap();
        assert!(store.0.lock().unwrap().job.is_none());
        let exit = child.lock().unwrap().try_wait().unwrap().expect("reaped");
        assert!(!exit.success());

        let run = |id: &str, input: &Value| {
            store.start(id.into(), typed(input)).unwrap();
            let status = ready(&store);
            let bytes = {
                let locked = store.0.lock().unwrap();
                let state = locked.job.as_ref().unwrap().state.lock().unwrap();
                assert_eq!(status, "done", "{:?}", state.error);
                state.result.clone().unwrap()
            };
            store.cancel(id).unwrap();
            let output: Value = serde_json::from_slice(&bytes).unwrap();
            assert_eq!(output["version"], 1);
            assert_eq!(output["method"], "fixed-profile-structure-fit-v1");
            for key in ["source_sha256", "operation_sha256"] {
                assert_eq!(output[key], input["request"][key]);
            }
            let digest = output["request_sha256"].as_str().unwrap();
            assert_eq!(digest.len(), 64);
            assert!(
                digest
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
            );
            let result = &output["result"];
            assert_eq!(result["status"], "supported-local");
            assert_eq!(result["projected_rank"], 2);
            assert_eq!(result["sensitivity_stable"], true);
            assert_eq!(result["offsets"].as_array().unwrap().len(), 2);
            (bytes, output)
        };
        let (bytes, first) = run("structure", &wire);
        let (replayed, second) = run("replay-structure", &wire);
        assert_eq!(first["request_sha256"], second["request_sha256"]);
        assert!(bytes == replayed, "non-deterministic structural payload");

        // One ULP on a held-out intensity must affect the digest but not the fit.
        let i = wire["request"]["held_out"]
            .as_array()
            .unwrap()
            .iter()
            .position(|flag| flag == true)
            .unwrap();
        let intensity = |v: &Value| {
            v["request"]["intensity"][i]
                .as_str()
                .unwrap()
                .parse::<f64>()
                .unwrap()
        };
        let next = intensity(&wire).next_up();
        wire["request"]["intensity"][i] = Value::String(next.to_string());
        let serialized = serde_json::to_value(typed(&wire)).unwrap();
        assert_eq!(intensity(&serialized).to_bits(), next.to_bits());
        let (_, changed) = run("held-structure", &wire);
        assert_ne!(first["request_sha256"], changed["request_sha256"]);
        for key in ["offsets", "scale", "train_chi2", "sensitivity"] {
            assert_eq!(first["result"][key], changed["result"][key], "{key}");
        }
    }

    #[test]
    #[ignore = "requires APIO_XRD_WORKER_EXE and synthetic broad APIO_STRUCTURE_WORKER_FIXTURE"]
    fn real_structure_catalog_summary_preserves_one_ulp_across_broker() {
        use apio_xrd::WorkerRequest;
        use serde_json::{json, Value};

        assert!(std::env::var_os("APIO_XRD_WORKER_EXE").is_some());
        let path =
            std::env::var_os("APIO_STRUCTURE_WORKER_FIXTURE").expect("synthetic C/O fixture");
        let fit: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        let q = &fit["request"];
        let store = XrdStore::default();
        let preview = |id: &str, max: f64| {
            let input: WorkerRequest = serde_json::from_value(json!({
                "action":"summarize-structure-catalog-v1","request":{
                    "version":1,"cif":q["cif"],"source_sha256":q["source_sha256"],"operation_sha256":q["operation_sha256"],
                    "min_two_theta_deg":"9.876","max_two_theta_deg":max.to_string(),"wavelength_a":q["geometry"]["wavelength_a"]
                }
            })).unwrap();
            store.start(id.into(), input).unwrap();
            let status = ready(&store);
            let result: Value = {
                let locked = store.0.lock().unwrap();
                let state = locked.job.as_ref().unwrap().state.lock().unwrap();
                assert_eq!(status, "done", "{:?}", state.error);
                serde_json::from_slice(state.result.as_ref().unwrap()).unwrap()
            };
            store.cancel(id).unwrap();
            assert_eq!(
                result["max_two_theta_deg"]
                    .as_str()
                    .unwrap()
                    .parse::<f64>()
                    .unwrap()
                    .to_bits(),
                max.to_bits()
            );
            assert_eq!(result["source_sha256"], q["source_sha256"]);
            assert!(result["signed_center_count"].as_u64().unwrap() > 0);
            assert!(result.get("reflections").is_none());
            result
        };
        let hi = 33.234_f64;
        let original = preview("catalog-original", hi);
        let replay = preview("catalog-replay", hi);
        let nudged = preview("catalog-nudged", hi.next_up());
        assert_eq!(original, replay);
        assert_eq!(
            original["signed_center_count"],
            nudged["signed_center_count"]
        );
        assert_eq!(original["center_span_deg"], nudged["center_span_deg"]);
        assert_ne!(original["catalog_sha256"], nudged["catalog_sha256"]);
    }

    #[test]
    #[ignore = "requires APIO_XRD_WORKER_EXE and generated APIO_JOINT_CIF_BROKER_FIXTURE"]
    fn real_joint_cif_broker_preserves_both_original_paths_and_returns_receipts() {
        use serde_json::{json, Value};
        use sha2::{Digest, Sha256};
        let fixture =
            std::env::var_os("APIO_JOINT_CIF_BROKER_FIXTURE").expect("synthetic two-phase fixture");
        assert!(std::env::var_os("APIO_XRD_WORKER_EXE").is_some());
        let input: Value = serde_json::from_slice(&std::fs::read(fixture).unwrap()).unwrap();
        let store = XrdStore::default();
        let start = |id: &str, request: &Value| {
            store
                .start(id.into(), serde_json::from_value(request.clone()).unwrap())
                .unwrap();
            assert_eq!(ready(&store), "done");
        };
        start("joint-preview", &input);
        let report: Value =
            serde_json::from_slice(&store.take_renderer_result("joint-preview").unwrap()).unwrap();
        assert_eq!(report["result"]["status"], "supported-local");
        let fit_request_sha = report["request_sha256"].as_str().unwrap();
        assert_eq!(
            store
                .begin_cif_save("joint-preview", fit_request_sha)
                .err()
                .as_deref(),
            Some("XRD_CIF_SAVE_WRONG_JOB")
        );
        store.cancel("joint-preview").unwrap();

        let dir = tempfile::tempdir().unwrap();
        let original: [&str; 2] =
            std::array::from_fn(|i| input["request"]["phases"][i]["cif"].as_str().unwrap());
        let paths = [
            dir.path().join("original1.cif"),
            dir.path().join("original2.cif"),
        ];
        for i in 0..2 {
            std::fs::write(&paths[i], original[i]).unwrap();
        }
        let alias = dir.path().join("alias.cif");
        std::fs::hard_link(&paths[0], &alias).unwrap();
        for phase in 0..2 {
            let export = json!({"action":"export-joint-structure-cif-v1","request":{
                "version":1,"fit":input["request"],"fit_request_sha256":fit_request_sha,"phase":phase
            }});
            let id = format!("joint-export-{phase}");
            start(&id, &export);
            assert_eq!(
                store.take_renderer_result(&id).err().as_deref(),
                Some("XRD_CIF_SAVE_ONLY")
            );
            for existing in paths.iter().chain(std::iter::once(&alias)) {
                let ticket = store.begin_cif_save(&id, fit_request_sha).unwrap();
                assert!(store.finish_cif_save(ticket, existing).is_err());
            }
            let copy = dir.path().join(format!("copy-{phase}.cif"));
            let ticket = store.begin_cif_save(&id, fit_request_sha).unwrap();
            let receipt = store.finish_cif_save(ticket, &copy).unwrap();
            let bytes = std::fs::read(&copy).unwrap();
            assert_eq!(
                receipt.source_sha256,
                format!("{:x}", Sha256::digest(original[phase]))
            );
            assert_eq!(
                receipt.output_sha256,
                format!("{:x}", Sha256::digest(&bytes))
            );
            assert_eq!(receipt.fit_request_sha256, fit_request_sha);
            assert_ne!(bytes, original[phase].as_bytes());
            assert!(apio_xrd::structure_input::ExplicitStructure::read(
                std::str::from_utf8(&bytes).unwrap()
            )
            .is_ok());
            let ticket = store.begin_cif_save(&id, fit_request_sha).unwrap();
            assert!(store.finish_cif_save(ticket, &copy).is_err());
            assert_eq!(std::fs::read(copy).unwrap(), bytes);
            for i in 0..2 {
                assert_eq!(std::fs::read(&paths[i]).unwrap(), original[i].as_bytes());
            }
            assert_eq!(std::fs::read(&alias).unwrap(), original[0].as_bytes());
            store.cancel(&id).unwrap();
        }
    }

    #[test]
    #[ignore = "requires APIO_XRD_WORKER_EXE and generated APIO_FIT_CIF_BROKER_FIXTURE"]
    fn real_fit_cif_save_cannot_replace_or_reuse_an_old_job() {
        use serde_json::{Value, json};
        use sha2::{Digest, Sha256};

        assert!(std::env::var_os("APIO_XRD_WORKER_EXE").is_some());
        let file =
            std::env::var_os("APIO_FIT_CIF_BROKER_FIXTURE").expect("synthetic scalar fit fixture");
        let input: Value = serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap();
        let store = XrdStore::default();
        let start = |id: &str, request: &Value| {
            store
                .start(id.into(), serde_json::from_value(request.clone()).unwrap())
                .unwrap();
            assert_eq!(ready(&store), "done");
        };
        start("ordinary-fit", &input);
        let fit: Value = serde_json::from_slice(
            &store.take_renderer_result("ordinary-fit").unwrap(),
        ).unwrap();
        assert_eq!(
            store.take_renderer_result("ordinary-fit").err().as_deref(),
            Some("XRD_RESULT_TAKEN")
        );
        let request_sha = fit["request_sha256"].as_str().unwrap();
        assert_eq!(
            store
                .begin_cif_save("ordinary-fit", request_sha)
                .err()
                .as_deref(),
            Some("XRD_CIF_SAVE_WRONG_JOB")
        );
        store.cancel("ordinary-fit").unwrap();
        let export = json!({"action":"export-structure-fit-cif-v1","request":{
            "version":1,"fit":input["request"],"fit_request_sha256":request_sha
        }});
        start("current-export", &export);
        assert_eq!(
            store.take_renderer_result("current-export").err().as_deref(),
            Some("XRD_CIF_SAVE_ONLY")
        );
        assert_eq!(
            store
                .begin_cif_save("current-export", &"0".repeat(64))
                .err()
                .as_deref(),
            Some("XRD_STRUCTURE_FIT_STALE")
        );
        let first = store.begin_cif_save("current-export", request_sha).unwrap();
        assert!(store.begin_cif_save("current-export", request_sha).is_err());
        let dir = tempfile::tempdir().unwrap();
        let old_path = dir.path().join("source.cif");
        let new_path = dir.path().join("copy.cif");
        let original = input["request"]["cif"].as_str().unwrap();
        std::fs::write(&old_path, original).unwrap();
        assert!(store.finish_cif_save(first, &old_path).is_err());
        assert_eq!(std::fs::read(&old_path).unwrap(), original.as_bytes());

        let stale = store.begin_cif_save("current-export", request_sha).unwrap();
        store.cancel("current-export").unwrap();
        start("current-export", &export);
        assert_eq!(
            store.take_renderer_result("current-export").err().as_deref(),
            Some("XRD_CIF_SAVE_ONLY")
        );
        assert!(store.finish_cif_save(stale, &new_path).is_err());
        assert!(!new_path.exists());

        let ticket = store.begin_cif_save("current-export", request_sha).unwrap();
        let result = store.finish_cif_save(ticket, &new_path).unwrap();
        let copy = std::fs::read(&new_path).unwrap();
        assert_eq!(
            result.source_sha256,
            format!("{:x}", Sha256::digest(original))
        );
        assert_eq!(result.output_sha256, format!("{:x}", Sha256::digest(&copy)));
        assert_ne!(copy, original.as_bytes());
        assert_eq!(std::fs::read(&old_path).unwrap(), original.as_bytes());
        assert!(
            store
                .finish_cif_save(
                    store.begin_cif_save("current-export", request_sha).unwrap(),
                    &new_path
                )
                .is_err()
        );
        assert_eq!(std::fs::read(&new_path).unwrap(), copy);
        assert_eq!(result.fit_request_sha256, request_sha);
        let receipt = serde_json::to_value(&result).unwrap();
        assert_eq!(
            receipt,
            json!({
                "fit_request_sha256": request_sha,
                "source_sha256": format!("{:x}", Sha256::digest(original)),
                "output_sha256": format!("{:x}", Sha256::digest(&copy)),
            })
        );
        let consumed = store.begin_cif_save("current-export", request_sha).unwrap();
        {
            let locked = store.0.lock().unwrap();
            let mut state = locked.job.as_ref().unwrap().state.lock().unwrap();
            assert!(state.result.take().is_some());
        }
        let no_file = dir.path().join("consumed.cif");
        assert!(store.finish_cif_save(consumed, &no_file).is_err());
        assert!(!no_file.exists());
        store.cancel("current-export").unwrap();
    }

    #[test]
    #[ignore = "requires APIO_XRD_WORKER_EXE and generated APIO_FIT_CIF_BROKER_FIXTURE"]
    fn real_fit_cif_broker_exports_only_the_replayed_supported_cif() {
        use apio_xrd::WorkerRequest;
        use serde_json::{Value, json};
        use sha2::{Digest, Sha256};

        assert!(std::env::var_os("APIO_XRD_WORKER_EXE").is_some());
        let file =
            std::env::var_os("APIO_FIT_CIF_BROKER_FIXTURE").expect("synthetic scalar fit fixture");
        let fixture_bytes = std::fs::read(&file).unwrap();
        let original: Value = serde_json::from_slice(&fixture_bytes).unwrap();
        assert_eq!(original["action"], "fit-structure-v1");
        let store = XrdStore::default();
        let run = |id: &str, request: &Value, expected: &str| {
            let input: WorkerRequest = serde_json::from_value(request.clone()).unwrap();
            store.start(id.into(), input).unwrap();
            let status = ready(&store);
            let result = {
                let locked = store.0.lock().unwrap();
                let state = locked.job.as_ref().unwrap().state.lock().unwrap();
                assert_eq!(status, expected, "{:?}", state.error);
                (state.result.clone(), state.error.clone())
            };
            store.cancel(id).unwrap();
            result
        };
        let (old_bytes, _) = run("before-fit-cif", &original, "done");
        let fit: Value = serde_json::from_slice(&old_bytes.unwrap()).unwrap();
        assert_eq!(fit["result"]["status"], "supported-local");
        assert_eq!(fit["result"]["sensitivity_stable"], true);
        let source = original["request"]["cif"].as_str().unwrap();
        assert_eq!(
            format!("{:x}", Sha256::digest(source)),
            fit["source_sha256"]
        );
        let export = json!({"action":"export-structure-fit-cif-v1","request":{
            "version":1,"fit":original["request"],"fit_request_sha256":fit["request_sha256"]
        }});
        let (bytes, _) = run("export-fit-cif", &export, "done");
        let bytes = bytes.unwrap();
        let result: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(result["version"], 1);
        assert_eq!(result["method"], "fixed-profile-structure-fit-cif-v1");
        assert_eq!(result["fit"], fit);
        let text = result["cif"].as_str().unwrap();
        assert_eq!(
            format!("{:x}", Sha256::digest(text)),
            result["output_sha256"]
        );
        let prefix = "O1 O ";
        let row: Vec<_> = text
            .lines()
            .find(|line| line.starts_with(prefix))
            .unwrap()
            .split_ascii_whitespace()
            .collect();
        let x: f64 = row[2].parse().unwrap();
        assert_eq!(row[2], row[3]);
        assert!((x - 0.21724894120804103).abs() < 1e-8);
        let replaced = source.replace(
            "O1 O 0.22 0.22 0.37 0.83 1.1",
            &format!("O1 O {} {} 0.37 0.83 1.1", row[2], row[3]),
        );
        assert_eq!(replaced, text);
        assert_eq!(
            run("export-fit-cif-again", &export, "done").0.unwrap(),
            bytes
        );

        let mut stale = export.clone();
        let held = stale["request"]["fit"]["held_out"]
            .as_array()
            .unwrap()
            .iter()
            .position(|v| v == true)
            .unwrap();
        let prior: f64 = stale["request"]["fit"]["intensity"][held]
            .as_str()
            .unwrap()
            .parse()
            .unwrap();
        stale["request"]["fit"]["intensity"][held] = prior.next_up().to_string().into();
        let (invalid, error) = run("stale-fit-cif", &stale, "error");
        assert!(invalid.is_none());
        assert!(error.unwrap().contains("XRD_STRUCTURE_FIT_STALE"));
        let mut with_path = export;
        with_path["request"]["path"] = "unused.cif".into();
        assert!(serde_json::from_value::<WorkerRequest>(with_path).is_err());
        assert_eq!(std::fs::read(file).unwrap(), fixture_bytes);
    }

    #[test]
    #[ignore = "requires a native worker and APIO_CATALOG_ADP_WORKER_FIXTURE"]
    fn real_adp_catalog_broker_rejects_an_omitted_reflection_without_partial_result() {
        use apio_xrd::WorkerRequest;
        use serde_json::Value;

        assert!(std::env::var_os("APIO_XRD_WORKER_EXE").is_some());
        let path = std::env::var_os("APIO_CATALOG_ADP_WORKER_FIXTURE").expect("synthetic catalog fixture");
        let mut wire: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        let store = XrdStore::default();
        let run = |id: &str, request: &Value, expected: &str| {
            let input: WorkerRequest = serde_json::from_value(request.clone()).unwrap();
            let reserialized = serde_json::to_value(&input).unwrap();
            assert_eq!(reserialized["request"]["catalog"], request["request"]["catalog"]);
            store.start(id.into(), input).unwrap();
            let status = ready(&store);
            let result = {
                let locked = store.0.lock().unwrap();
                let state = locked.job.as_ref().unwrap().state.lock().unwrap();
                assert_eq!(status, expected, "{:?}", state.error);
                (state.result.clone(), state.error.clone())
            };
            store.cancel(id).unwrap();
            result
        };
        let (bytes, _) = run("all-hkl", &wire, "done");
        let r: Value = serde_json::from_slice(&bytes.unwrap()).unwrap();
        assert_eq!(r["catalog_sha256"], wire["request"]["catalog"]["catalog_sha256"]);
        assert_eq!(r["result"]["status"], "supported-local");
        wire["request"]["fit"]["reflections"].as_array_mut().unwrap().pop();
        let (bytes, error) = run("omitted-hkl", &wire, "error");
        assert!(bytes.is_none());
        assert!(error.unwrap().contains("XRD_STRUCTURE_CATALOG_HKL_MISMATCH"));
    }

    #[test]
    #[ignore = "requires a native worker and APIO_LP_PREVIEW_WORKER_FIXTURE"]
    fn real_synthetic_lp_broker_binds_precise_grid_and_refuses_stale_catalog() {
        use apio_xrd::WorkerRequest;
        use serde_json::{Value,json};
        assert!(std::env::var_os("APIO_XRD_WORKER_EXE").is_some());
        let path = std::env::var_os("APIO_LP_PREVIEW_WORKER_FIXTURE").expect("synthetic LP fixture");
        let mut wire: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        let store = XrdStore::default();
        let run = |id: &str, request: &Value, expected: &str| {
            let input: WorkerRequest = serde_json::from_value(request.clone()).unwrap();
            let reserialized = serde_json::to_value(&input).unwrap();
            assert_eq!(reserialized["request"]["x_deg"], request["request"]["x_deg"]);
            store.start(id.into(), input).unwrap();
            let status = ready(&store);
            let result = {
                let locked = store.0.lock().unwrap();
                let state = locked.job.as_ref().unwrap().state.lock().unwrap();
                assert_eq!(status, expected, "{:?}", state.error);
                (state.result.clone(), state.error.clone())
            };
            store.cancel(id).unwrap();
            result
        };
        // Use the canonical spelling written by Rust before checking the
        // actual second-hop power-of-two precise grid transmission.
        let typed: WorkerRequest = serde_json::from_value(wire).unwrap();
        wire = serde_json::to_value(&typed).unwrap();
        let (bytes, _) = run("lp-original", &wire, "done");
        let first: Value = serde_json::from_slice(&bytes.unwrap()).unwrap();
        assert_eq!(first["signed_center_count"], 1280);
        assert_eq!(first["support_status"], "finite-only");
        assert_eq!(first["scientific_validation"], "not-evaluated");
        let x = wire["request"]["x_deg"][1].as_str().unwrap().parse::<f64>().unwrap();
        wire["request"]["x_deg"][1] = json!(x.next_up().to_string());
        let (bytes, _) = run("lp-nudged", &wire, "done");
        let second: Value = serde_json::from_slice(&bytes.unwrap()).unwrap();
        assert_ne!(first["preview_sha256"], second["preview_sha256"]);
        assert_eq!(first["table_sha256"], second["table_sha256"]);
        wire["request"]["catalog"]["catalog_sha256"] = json!("0".repeat(64));
        let (bytes, error) = run("lp-stale", &wire, "error");
        assert!(bytes.is_none());
        assert!(error.unwrap().contains("XRD_LP_PREVIEW_STALE"));
    }



    #[test]
    #[ignore = "requires a native worker and APIO_QPA_SYNTHETIC_WORKER_FIXTURE"]
    fn real_synthetic_qpa_broker_preserves_named_order_and_refuses_stale_phase() {
        use apio_xrd::WorkerRequest;
        use serde_json::{Value,json};
        assert!(std::env::var_os("APIO_XRD_WORKER_EXE").is_some());
        let path = std::env::var_os("APIO_QPA_SYNTHETIC_WORKER_FIXTURE").expect("synthetic fractional fixture");
        let mut wire: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        let store = XrdStore::default();
        let run = |id: &str, request: &Value, expected: &str| {
            let input: WorkerRequest = serde_json::from_value(request.clone()).unwrap();
            store.start(id.into(), input).unwrap();
            let status = ready(&store);
            let result = {
                let locked = store.0.lock().unwrap();
                let state = locked.job.as_ref().unwrap().state.lock().unwrap();
                assert_eq!(status, expected, "{:?}", state.error);
                (state.result.clone(), state.error.clone())
            };
            store.cancel(id).unwrap();
            result
        };
        let (bytes, _) = run("qpa-three-known", &wire, "done");
        let result: Value = serde_json::from_slice(&bytes.unwrap()).unwrap();
        assert_eq!(result["support_status"], "finite-only");
        assert_eq!(result["scientific_validation"], "not-evaluated");
        let phases = result["phases"].as_array().unwrap();
        assert_eq!(phases.len(), 3);
        for (i,(r, wt)) in phases.iter().zip([31.37_f64,34.42,34.21]).enumerate() {
            assert_eq!(r["source_sha256"], wire["request"]["phases"][i]["source_sha256"]);
            assert!((r["relative_weight_pct"].as_f64().unwrap() - wt).abs() < 1e-8);
        }
        wire["request"]["phases"][1]["reference_catalog_sha256"] = json!("f".repeat(64));
        let (bytes, error) = run("qpa-stale-second", &wire, "error");
        assert!(bytes.is_none());
        assert!(error.unwrap().contains("XRD_QPA_CATALOG_STALE"));
    }


    #[test]
    #[ignore = "requires a native worker and APIO_QPA_SPECTRUM_WORKER_FIXTURE"]
    fn real_synthetic_spectrum_broker_recovers_three_phase_fixture() {
        use apio_xrd::WorkerRequest;
        use serde_json::Value;
        assert!(std::env::var_os("APIO_XRD_WORKER_EXE").is_some());
        let path = std::env::var_os("APIO_QPA_SPECTRUM_WORKER_FIXTURE").expect("synthetic five-line fixture");
        let mut wire: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        let store = XrdStore::default();
        let run = |id: &str, request: &Value, expected: &str| {
            let input: WorkerRequest = serde_json::from_value(request.clone()).unwrap();
            store.start(id.into(), input).unwrap();
            let status = ready(&store);
            let result = {
                let locked = store.0.lock().unwrap();
                let state = locked.job.as_ref().unwrap().state.lock().unwrap();
                assert_eq!(status, expected, "{:?}", state.error);
                (state.result.clone(), state.error.clone())
            };
            store.cancel(id).unwrap();
            result
        };
        let (bytes, _) = run("spectrum-qpa-ready", &wire, "done");
        let result: Value = serde_json::from_slice(&bytes.unwrap()).unwrap();
        assert_eq!(result["support_status"], "finite-only");
        assert_eq!(result["scientific_validation"], "not-evaluated");
        let phases = result["phases"].as_array().unwrap();
        assert_eq!(phases.len(), 3);
        for (r, wt) in phases.iter().zip([31.37_f64,34.42,34.21]) {
            assert_eq!(r["signed_center_counts"].as_array().unwrap().len(),5);
            assert!((r["relative_weight_pct"].as_f64().unwrap() - wt).abs() < 1e-8);
        }
        wire["request"]["phases"][2]["catalog_sha256_by_line"].as_array_mut().unwrap().swap(0,1);
        let (bytes,error) = run("spectrum-qpa-stale-line", &wire, "error");
        assert!(bytes.is_none());
        assert!(error.unwrap().contains("XRD_STRUCTURE_SPECTRUM_STALE"));
    }


    #[test]
    #[ignore = "requires a native worker and APIO_QPA_ANGULAR_WORKER_FIXTURE"]
    fn real_synthetic_angular_qpa_broker_recovers_three_phase_fixture() {
        use apio_xrd::WorkerRequest;
        use serde_json::{Value,json};
        assert!(std::env::var_os("APIO_XRD_WORKER_EXE").is_some());
        let path = std::env::var_os("APIO_QPA_ANGULAR_WORKER_FIXTURE").expect("synthetic angular fixture");
        let mut wire: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        let store = XrdStore::default();
        let run = |id: &str, request: &Value, expected: &str| {
            let input: WorkerRequest = serde_json::from_value(request.clone()).unwrap();
            store.start(id.into(), input).unwrap();
            let status = ready(&store);
            let result = {
                let locked = store.0.lock().unwrap();
                let state = locked.job.as_ref().unwrap().state.lock().unwrap();
                assert_eq!(status, expected, "{:?}", state.error);
                (state.result.clone(), state.error.clone())
            };
            store.cancel(id).unwrap();
            result
        };
        let (bytes, _) = run("angular-qpa-ready", &wire, "done");
        let result: Value = serde_json::from_slice(&bytes.unwrap()).unwrap();
        assert_eq!(result["support_status"], "finite-only");
        assert_eq!(result["scientific_validation"], "not-evaluated");
        assert_eq!(result["angular"]["low_fwhm_deg"], "0.03");
        assert_eq!(result["angular"]["high_fwhm_deg"], "0.14");
        let phases = result["phases"].as_array().unwrap();
        assert_eq!(phases.len(), 3);
        for (r, wt) in phases.iter().zip([31.37_f64,34.42,34.21]) {
            assert_eq!(r["signed_center_counts"].as_array().unwrap().len(),5);
            assert!((r["relative_weight_pct"].as_f64().unwrap() - wt).abs() < 1e-8);
        }
        wire["request"]["angular"]["domain_two_theta_deg"][1]=json!("120");
        let (bytes,error) = run("angular-qpa-incomplete-domain", &wire, "error");
        assert!(bytes.is_none());
        assert!(error.unwrap().contains("XRD_STRUCTURE_SPECTRUM_ANGULAR"));
    }


    #[test]
    #[ignore = "requires APIO_XRD_WORKER_EXE and local independent APIO_FIXED_ADP_WORKER_FIXTURE"]
    fn real_fixed_adp_broker_separates_inspection_and_coordinate_fit() {
        use apio_xrd::WorkerRequest;
        use serde_json::{Value,json};

        assert!(std::env::var_os("APIO_XRD_WORKER_EXE").is_some());
        let path = std::env::var_os("APIO_FIXED_ADP_WORKER_FIXTURE").expect("synthetic ADP fixture");
        let fit: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        let cif = &fit["request"]["cif"];
        let store = XrdStore::default();
        let run = |id: &str, wire: &Value, expected: &str| {
            let input: WorkerRequest = serde_json::from_value(wire.clone()).unwrap();
            let reserialized = serde_json::to_value(&input).unwrap();
            assert_eq!(reserialized["request"]["cif"], *cif);
            store.start(id.into(), input).unwrap();
            let status = ready(&store);
            let result = {
                let locked = store.0.lock().unwrap();
                let state = locked.job.as_ref().unwrap().state.lock().unwrap();
                assert_eq!(status, expected, "{:?}", state.error);
                state.result.clone()
            };
            store.cancel(id).unwrap();
            result.map(|bytes| serde_json::from_slice::<Value>(&bytes).unwrap())
        };
        let strict = json!({"action":"inspect-structure-v1","request":{"version":1,"cif":cif}});
        assert!(run("strict", &strict, "error").is_none());
        let overview = json!({"action":"inspect-structure-fixed-adp-v1","request":{"version":1,"cif":cif}});
        let inspected = run("review", &overview, "done").unwrap();
        assert_eq!(inspected["method"], "fixed-adp-structure-inspection-v1");
        assert_eq!(inspected["fixed_anisotropic_count"], 1);
        assert!(inspected["sites"][0]["occupants"][0]["b_iso_a2"].is_null());
        let result = run("fixed-adp", &fit, "done").unwrap();
        assert_eq!(result,run("replay", &fit, "done").unwrap());
        assert_eq!(result["method"], "fixed-profile-structure-fit-adp-v1");
        assert_eq!(result["fixed_anisotropic_count"], 1);
        assert_eq!(result["result"]["status"], "supported-local");
        assert!((result["result"]["offsets"][0].as_f64().unwrap() - 0.021879808695904696).abs() < 1e-8);
        for key in ["source_sha256","operation_sha256"] {
            assert_eq!(result[key],inspected[key]);
        }
    }

    #[test]
    #[ignore = "requires APIO_XRD_WORKER_EXE for the real VESTA preview sidecar"]
    fn real_vesta_preview_preserves_the_original_crlf_across_broker() {
        use apio_xrd::WorkerRequest;
        use serde_json::{Value, json};

        assert!(std::env::var_os("APIO_XRD_WORKER_EXE").is_some());
        // Mathematically closed 2-op group after the narrow half-translation
        // repair, explicitly marked as a VESTA export. No user file in this test.
        let original = "data_VESTA_demo\n_cell_length_a 5\n_cell_length_b 6\n_cell_length_c 7\n_cell_angle_alpha 90\n_cell_angle_beta 90\n_cell_angle_gamma 90\nloop_\n_space_group_symop_operation_xyz\n'x, y, z'\n'-x, -y, -z+1/2t'\nloop_\n_atom_site_label\n_atom_site_type_symbol\n_atom_site_fract_x\n_atom_site_fract_y\n_atom_site_fract_z\nC1 C .11 .22 .33\n".replace('\n', "\r\n");
        let store = XrdStore::default();
        let run = |id: &str, action: &str, cif: &str, expected: &str| {
            let input: WorkerRequest = serde_json::from_value(
                json!({"action":action,"request":{"version":1,"cif":cif}}),
            ).unwrap();
            let reserialized = serde_json::to_value(&input).unwrap();
            assert_eq!(reserialized["request"]["cif"], cif);
            store.start(id.into(), input).unwrap();
            let status = ready(&store);
            let result = {
                let locked = store.0.lock().unwrap();
                let state = locked.job.as_ref().unwrap().state.lock().unwrap();
                assert_eq!(status, expected, "{:?}", state.error);
                state.result.clone()
            };
            store.cancel(id).unwrap();
            result.map(|bytes| serde_json::from_slice::<Value>(&bytes).unwrap())
        };
        assert!(run("strict", "inspect-structure-v1", &original, "error").is_none());
        let preview = run("draft", "preview-vesta-operations-v1", &original, "done").unwrap();
        let derived = preview["normalized_cif"].as_str().unwrap();
        assert_eq!(derived, original.replace("+1/2t", "+1/2"));
        assert_eq!(preview["replacement_count"], 1);
        let checked = run("derived", "inspect-structure-v1", derived, "done").unwrap();
        assert_eq!(checked["source_sha256"], preview["normalized_sha256"]);
        assert_eq!(checked["operation_sha256"], preview["operation_sha256"]);
        assert!(run("still-strict", "inspect-structure-v1", &original, "error").is_none());
    }

    #[test]
    #[ignore = "requires APIO_XRD_WORKER_EXE pointing to a native worker with large fixed Pawley"]
    fn real_large_pawley_drops_cancelled_job_and_preserves_wire_diagnostics() {
        check_large_xrd_broker("large-fixed-v1", "pawley", "apio-xrd-9");
    }
    #[test]
    #[ignore = "requires APIO_XRD_WORKER_EXE pointing to a native worker with large fixed Le Bail"]
    fn real_large_le_bail_drops_cancelled_job_and_preserves_wire_diagnostics() {
        check_large_xrd_broker("large-fixed-le-bail-v1", "le-bail", "apio-xrd-10");
    }
    fn check_large_xrd_broker(solver: &str, method: &str, engine: &str) {
        use serde_json::{Value, json};
        let x: Vec<_> = (0..401).map(|i| 10. + i as f64 / 10.).collect();
        let a = 12.4_f64;
        let center = 2. * (1.5406 / a).asin().to_degrees();
        let sigma = 0.18 / (2. * (2. * 2_f64.ln()).sqrt());
        let y: Vec<_> = x
            .iter()
            .map(|x| {
                if method == "le-bail" {
                    // Independent zero-peak signal; fixed reviewed background is 10.
                    10.
                } else {
                    10. + 120. * (-0.5 * ((x - center) / sigma).powi(2)).exp()
                        / (sigma * (2. * std::f64::consts::PI).sqrt())
                }
            })
            .collect();
        let structure = "data_test\n_cell_length_a 12.4\n_cell_length_b 13.1\n_cell_length_c 14.2\n_cell_angle_alpha 90\n_cell_angle_beta 90\n_cell_angle_gamma 90\n_space_group_name_H-M_alt 'P 1'\nloop_\n_atom_site_label\n_atom_site_type_symbol\n_atom_site_fract_x\n_atom_site_fract_y\n_atom_site_fract_z\nC1 C 0 0 0\n";
        // Start from JSON, as the Tauri command does, and let the broker
        // serialize the request once more using its precise wire adapters.
        let make = || {
            serde_json::from_value(json!({"action":"fit","request":{
            "x":x.iter().map(|v|v.to_string()).collect::<Vec<_>>(),
            "y":y.iter().map(|v|v.to_string()).collect::<Vec<_>>(),
            "phases":[{"id":"test","name":"Synthetic P 1","text":structure}],
            "settings":{"min_angle":"10","max_angle":"50","wavelength":1.5406,"wavelength2":null,"ratio":0.,
                "background_step":3.,"background_flex":1.,"cell_range":0.02,"zero_range":0.15,
                "layered":false,"instrument":null,"wpd":false,"profile_model":"voigt",
                "anchors":{"anchors":([10.,20.,40.,50.].map(|x|json!({"two_theta_deg":x,"level":10.,"tolerance":0.1}))),"reviewed":true,"source":"synthetic","independent_of_profile":true},
                "decomposition":{"solver":solver,"method":method,"gaussian_fwhm_deg":"0.18",
                  "lorentzian_fwhm_deg":"0","refine_cell":false,"refine_zero":false,"refine_width":false}}
        }})).unwrap()
        };
        let store = XrdStore::default();
        store.start("cancel-large".into(), make()).unwrap();
        let child = store.0.lock().unwrap().job.as_ref().unwrap().child.clone();
        store.cancel("cancel-large").unwrap();
        assert!(store.0.lock().unwrap().job.is_none());
        assert!(child.lock().unwrap().try_wait().unwrap().is_some());

        store.start("replay-large".into(), make()).unwrap();
        let status = ready(&store);
        {
            let locked = store.0.lock().unwrap();
            let state = locked.job.as_ref().unwrap().state.lock().unwrap();
            assert_eq!(status, "done", "{:?}", state.error);
            let result: Value = serde_json::from_slice(state.result.as_ref().unwrap()).unwrap();
            assert_eq!(result["engine_version"], engine);
            let report = &result["decomposition"];
            assert_eq!(report["method"], method);
            assert_eq!(report["stop"], "converged");
            for key in ["intensity_rank", "intensity_condition", "correlations"] {
                assert_eq!(report.get(key), Some(&Value::Null));
            }
            assert!(report["groups"].as_array().unwrap().len() > 256);
            assert!(result["rwp_pct"].as_f64().unwrap() < 1e-6);
            assert_eq!(result["x"].as_array().unwrap().len(), x.len());
        }
        store.cancel("replay-large").unwrap();
    }
    #[test]
    #[ignore = "requires APIO_XRD_WORKER_EXE pointing to the built desktop executable"]
    fn real_worker_cancellation_kills_the_owned_process_and_handles_early_cancel() {
        assert!(std::env::var_os("APIO_XRD_WORKER_EXE").is_some());
        let store = XrdStore::default();
        store.cancel("early").unwrap();
        assert_eq!(
            store.start("early".into(), request(true)).unwrap_err(),
            "XRD_CANCELLED"
        );
        store.start("cancel".into(), request(true)).unwrap();
        let child = store.0.lock().unwrap().job.as_ref().unwrap().child.clone();
        store.cancel("cancel").unwrap();
        assert!(store.0.lock().unwrap().job.is_none());
        assert!(child.lock().unwrap().try_wait().unwrap().is_some());
    }
}

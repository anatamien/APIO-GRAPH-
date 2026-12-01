//! One bounded, disposable process per calculation. Killing it cancels all work.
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
    child: Arc<Mutex<Child>>,
    state: Arc<Mutex<Status>>,
    started: Instant,
}
struct Status {
    status: &'static str,
    stage: String,
    error: Option<String>,
    result: Option<Vec<u8>>,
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
        if id.is_empty()
            || id.len() > 128
            || !id
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"-_".contains(&c))
        {
            return Err("XRD_REQUEST_ID".into());
        }
        if let apio_xrd::WorkerRequest::Fit { request: r } = &request {
            apio_xrd::validate(r).map_err(|e| e.to_string())?;
        }
        let bytes = serde_json::to_vec(&request).map_err(|_| "XRD_REQUEST_INVALID")?;
        if bytes.len() > apio_xrd::MAX_INPUT {
            return Err("XRD_REQUEST_TOO_LARGE".into());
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
#[tauri::command]
pub fn xrd_result(
    window: WebviewWindow,
    store: State<'_, XrdStore>,
    request_id: String,
) -> Result<tauri::ipc::Response, String> {
    main_window(&window)?;
    let mut store = store.0.lock().map_err(|_| "XRD_LOCK")?;
    let job = store
        .job
        .as_mut()
        .filter(|j| j.id == request_id)
        .ok_or("XRD_SESSION_MISSING")?;
    let mut state = job.state.lock().map_err(|_| "XRD_LOCK")?;
    if state.status != "done" {
        return Err("XRD_NOT_READY".into());
    }
    let bytes = state.result.take().ok_or("XRD_RESULT_TAKEN")?;
    Ok(tauri::ipc::Response::new(bytes))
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
    fn ready(store: &XrdStore) -> &'static str {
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
    #[ignore = "requires APIO_XRD_WORKER_EXE pointing to the built desktop executable"]
    fn real_worker_reads_bytes_and_releases_a_bounded_session() {
        assert!(std::env::var_os("APIO_XRD_WORKER_EXE").is_some());
        let store = XrdStore::default();
        store.start("read".into(), request(true)).unwrap();
        assert_eq!(ready(&store), "done");
        assert!(store
            .start("other".into(), request(true))
            .unwrap_err()
            .contains("BUSY"));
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

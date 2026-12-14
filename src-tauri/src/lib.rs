mod commands;
mod origin;
mod scherrer;
mod storage;
mod stored_zip;
mod workspace;
mod xrd;

use commands::FileAccess;
use std::path::PathBuf;
use tauri::{Emitter, Manager};

fn workspace_file(path: &std::path::Path) -> bool {
    storage::project_path(path)
        || path
            .extension()
            .and_then(|s| s.to_str())
            .is_some_and(|s| ["opj", "opju", "org"].contains(&s.to_ascii_lowercase().as_str()))
}

pub fn run() {
    if std::env::args_os().nth(1).is_some_and(|s|s=="--apio-xrd-worker") {
        if let Err(error)=apio_xrd::serve(){println!("E{error:#}");std::process::exit(1)}
        return;
    }
    let access = FileAccess::default();
    if let Ok(mut pending) = access.pending.lock() {
        pending.extend(
            std::env::args_os()
                .skip(1)
                .map(PathBuf::from)
                .filter(|path| workspace_file(path)),
        );
    }
    let app = tauri::Builder::default()
        .manage(access)
        .manage(xrd::XrdStore::default())
        .manage(origin::broker::OriginStore::default())
        .plugin(tauri_plugin_dialog::init())
        .on_window_event(|window, event| {
            if window.label() != "main" {
                return;
            }
            if let tauri::WindowEvent::DragDrop(tauri::DragDropEvent::Drop { paths, .. }) = event {
                let paths: Vec<PathBuf> = paths
                    .iter()
                    .filter_map(|path| path.canonicalize().ok())
                    .collect();
                let access = window.state::<FileAccess>();
                if let Ok(mut dropped) = access.dropped.lock() {
                    dropped.clear();
                    dropped.extend(paths.iter().cloned());
                }
                let _ = window.emit("apio://files-dropped", paths);
            }
        })
        .plugin(
            tauri::plugin::Builder::<tauri::Wry, ()>::new("local-navigation")
                .on_navigation(|_, url| {
                    let local_app = url.scheme() == "tauri"
                        || (url.scheme() == "http" && url.host_str() == Some("tauri.localhost"));
                    let local_dev = cfg!(debug_assertions)
                        && url.scheme() == "http"
                        && url.host_str() == Some("127.0.0.1")
                        && url.port() == Some(1420);
                    local_app || local_dev
                })
                .build(),
        )
        .invoke_handler(tauri::generate_handler![
            scherrer::xrd_scherrer_v1,
            xrd::xrd_start,
            xrd::xrd_start_archive,
            xrd::archive_preview::xrd_start_archive_preview_v1,
            xrd::xrd_poll,
            xrd::xrd_result,
            xrd::xrd_save_cif_copy,
            xrd::xrd_cancel,
            commands::open_file,
            commands::initial_file,
            commands::read_dropped_file,
            commands::begin_binary_transfer,
            commands::append_binary_transfer,
            commands::abort_binary_transfer,
            commands::save_project,
            commands::workspace_chunk,
            commands::save_passive_bytes,
            commands::workspace_recovery,
            commands::save_image,
            commands::save_data_table,
            commands::write_recovery,
            commands::read_recovery,
            commands::clear_recovery,
            origin::commands::origin_open,
            origin::commands::origin_cancel,
            origin::commands::origin_release,
            origin::commands::origin_cells,
            origin::commands::origin_resource,
            origin::commands::origin_export_attachment,
            origin::commands::origin_save,
            origin::recovery::origin_recovery_write,
            origin::recovery::origin_recovery_read,
            origin::recovery::origin_recovery_clear,
        ])
        .build(tauri::generate_context!())
        .expect("Could not start APIO GRAPH");
    app.run(|app, event| {
        #[cfg(target_os = "macos")]
        if let tauri::RunEvent::Opened { urls } = event {
            let access = app.state::<FileAccess>();
            if let Ok(mut pending) = access.pending.lock() {
                pending.extend(
                    urls.into_iter()
                        .filter_map(|url| url.to_file_path().ok())
                        .filter(|path| workspace_file(path)),
                );
            }
            let _ = app.emit("apio://open-file", ());
        }
        #[cfg(not(target_os = "macos"))]
        let _ = (app, event);
    });
}

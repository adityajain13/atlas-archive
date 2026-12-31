//! Commands for adding files, and the thread that takes them in one job after the other.

use crate::{blocking, changed, incoming, AppState};
use archive_library::{ImportProgress, Library};
use serde_json::json;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use tauri::{AppHandle, Emitter, Manager, State};
#[cfg(desktop)]
use tauri_plugin_dialog::DialogExt;

/// Held while `take_incoming` moves files, so two calls never move the same ones.
static INCOMING_LOCK: Mutex<()> = Mutex::new(());

/// One queued import.
pub(crate) struct ImportJob {
    pub(crate) id: u64,
    pub(crate) paths: Vec<PathBuf>,
    pub(crate) cancel: Arc<AtomicBool>,
}

/// Queues an import on the worker thread and returns its job number at once.
#[tauri::command]
pub async fn import_paths(state: State<'_, AppState>, paths: Vec<String>) -> Result<u64, String> {
    let id = state.next_job.fetch_add(1, Ordering::Relaxed) + 1;
    let cancel = Arc::new(AtomicBool::new(false));
    state
        .jobs
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(id, cancel.clone());
    let job = ImportJob {
        id,
        paths: paths.into_iter().map(PathBuf::from).collect(),
        cancel,
    };
    let sent = state
        .queue
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .send(job);
    if sent.is_err() {
        return Err("The import worker has stopped. Restart the app.".into());
    }
    Ok(id)
}

#[tauri::command]
pub fn cancel_import(state: State<'_, AppState>, job: u64) -> Result<(), String> {
    if let Some(flag) = state
        .jobs
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(&job)
    {
        flag.store(true, Ordering::Relaxed);
    }
    Ok(())
}

/// Asks for files (or a folder) to import. None when the person cancels.
#[cfg(desktop)]
#[tauri::command]
pub async fn pick_import_paths(
    app: AppHandle,
    window: tauri::WebviewWindow,
    folder: bool,
) -> Result<Option<Vec<String>>, String> {
    blocking(move || {
        let dialog = app
            .dialog()
            .file()
            .set_parent(&window)
            .add_filter("Books", &["epub", "pdf"]);
        let picked = if folder {
            dialog.blocking_pick_folder().map(|p| vec![p])
        } else {
            dialog.blocking_pick_files()
        };
        Ok(picked.map(|list| list.into_iter().map(|p| p.to_string()).collect()))
    })
    .await
}

/// Asks for files on the phone. The phone shell opens its own picker and sends the files through
/// `take_incoming`, so this answers None.
#[cfg(not(desktop))]
#[tauri::command]
pub async fn pick_import_paths(folder: bool) -> Result<Option<Vec<String>>, String> {
    let _ = folder;
    Ok(None)
}

/// Takes the files the phone shell has copied in and returns their paths. Empty when there are none.
#[tauri::command]
pub async fn take_incoming(app: AppHandle) -> Result<Vec<String>, String> {
    let root = app
        .path()
        .app_cache_dir()
        .map_err(|e| e.to_string())?
        .join("incoming");
    blocking(move || {
        let taken = incoming::take_ready(&root, &INCOMING_LOCK)
            .map_err(|e| format!("The files could not be read: {e}"))?;
        Ok(taken
            .into_iter()
            .map(|p| p.to_string_lossy().into_owned())
            .collect())
    })
    .await
}

pub(crate) fn start_import_worker(
    app: AppHandle,
    lib: Arc<Library>,
    jobs: Arc<Mutex<HashMap<u64, Arc<AtomicBool>>>>,
    incoming_root: PathBuf,
) -> mpsc::Sender<ImportJob> {
    let (tx, rx) = mpsc::channel::<ImportJob>();
    std::thread::spawn(move || {
        for job in rx {
            let progress_app = app.clone();
            lib.import(
                job.id,
                &job.paths,
                &mut |p: ImportProgress| {
                    let _ = progress_app.emit("import-progress", p);
                },
                &job.cancel,
            );
            incoming::remove_job_dirs(&incoming_root, &job.paths);
            jobs.lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(&job.id);
            changed(&app);
            // PDFs join the list of fics to get, and the page goes on from there.
            let _ = app.emit("wanted-changed", json!({}));
        }
    });
    tx
}

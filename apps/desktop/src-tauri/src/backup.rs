//! Backups of the library, on the PC only. Once a folder is chosen, one is made there every week
//! while the app runs. A restore is unpacked and checked first; the app then starts again on it.

use crate::{blocking, err, AppState};
use archive_library::{BackupInfo, Library};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::{AppHandle, Emitter, State};
use tauri_plugin_dialog::DialogExt;

const WEEK: i64 = 7 * 24 * 60 * 60;
/// Backups kept in the folder.
const KEEP: usize = 4;

/// What is remembered between runs.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Saved {
    folder: Option<PathBuf>,
    /// Seconds since 1970 of the last one that worked.
    last_at: Option<i64>,
    last_bytes: Option<u64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct BackupView {
    folder: Option<PathBuf>,
    last_at: Option<i64>,
    last_bytes: Option<u64>,
    running: bool,
    /// Why the last try did not work.
    problem: Option<String>,
}

#[derive(Default)]
struct Inner {
    saved: Saved,
    running: bool,
    problem: Option<String>,
}

pub struct Shared {
    file: PathBuf,
    inner: Mutex<Inner>,
    stop: AtomicBool,
}

impl Shared {
    pub fn new(file: PathBuf) -> Arc<Shared> {
        let saved = std::fs::read(&file)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        Arc::new(Shared {
            file,
            inner: Mutex::new(Inner {
                saved,
                ..Inner::default()
            }),
            stop: AtomicBool::new(false),
        })
    }

    /// Asks a running backup to stop before its next file. Used on exit.
    pub fn cancel(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }

    fn with<T>(&self, f: impl FnOnce(&mut Inner) -> T) -> T {
        f(&mut self.inner.lock().unwrap_or_else(|e| e.into_inner()))
    }

    fn save(&self) -> Result<(), String> {
        let bytes = self
            .with(|i| serde_json::to_vec_pretty(&i.saved))
            .map_err(|e| e.to_string())?;
        std::fs::write(&self.file, bytes)
            .map_err(|e| format!("The backup setting could not be saved: {e}"))
    }

    fn view(&self) -> BackupView {
        self.with(|i| BackupView {
            folder: i.saved.folder.clone(),
            last_at: i.saved.last_at,
            last_bytes: i.saved.last_bytes,
            running: i.running,
            problem: i.problem.clone(),
        })
    }

    fn due(&self, now: i64) -> bool {
        self.with(|i| {
            i.saved.folder.is_some() && i.saved.last_at.is_none_or(|at| (now - at).abs() >= WEEK)
        })
    }
}

fn tell(app: &AppHandle) {
    let _ = app.emit("backup-changed", json!({}));
}

/// Looks every hour whether a week has passed. A folder that is not there, such as a drive that is
/// not plugged in, is tried again an hour later.
pub fn start_clock(app: AppHandle, lib: Arc<Library>, shared: Arc<Shared>) {
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(120));
        loop {
            if shared.due(archive_library::dates::now_secs()) {
                run(&app, &lib, &shared);
            }
            std::thread::sleep(Duration::from_secs(3600));
        }
    });
}

/// Makes one backup, unless one is being made.
fn run(app: &AppHandle, lib: &Library, shared: &Shared) {
    let Some(folder) = shared.with(|i| {
        let folder = i.saved.folder.clone().filter(|_| !i.running)?;
        i.running = true;
        i.problem = None;
        Some(folder)
    }) else {
        return;
    };
    shared.stop.store(false, Ordering::Relaxed);
    tell(app);
    let done = lib.back_up(&folder, KEEP, &|| !shared.stop.load(Ordering::Relaxed));
    shared.with(|i| {
        i.running = false;
        match &done {
            Ok(info) => {
                i.saved.last_at = Some(archive_library::dates::now_secs());
                i.saved.last_bytes = Some(info.bytes);
            }
            Err(e) => i.problem = Some(e.to_string()),
        }
    });
    if done.is_ok() {
        if let Err(e) = shared.save() {
            shared.with(|i| i.problem = Some(e));
        }
    }
    tell(app);
}

fn begin(app: AppHandle, state: &AppState) {
    let (lib, shared) = (state.lib.clone(), state.backup.clone());
    std::thread::spawn(move || run(&app, &lib, &shared));
}

#[tauri::command]
pub fn backup_state(state: State<'_, AppState>) -> BackupView {
    state.backup.view()
}

#[tauri::command]
pub fn backup_now(app: AppHandle, state: State<'_, AppState>) {
    begin(app, &state);
}

/// Asks for the folder, and makes the first backup there. False when the person cancels.
#[tauri::command]
pub async fn backup_pick_folder(
    app: AppHandle,
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
) -> Result<bool, String> {
    let dialog = app.dialog().file().set_parent(&window);
    let picked = blocking(move || Ok(dialog.blocking_pick_folder())).await?;
    let Some(folder) = picked.and_then(|p| p.into_path().ok()) else {
        return Ok(false);
    };
    state.backup.with(|i| {
        i.saved.folder = Some(folder);
        i.saved.last_at = None;
        i.problem = None;
    });
    state.backup.save()?;
    begin(app, &state);
    Ok(true)
}

/// No more backups by themselves. The ones that were made stay where they are.
#[tauri::command]
pub fn backup_off(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    state.backup.cancel();
    state.backup.with(|i| {
        i.saved = Saved::default();
        i.problem = None;
    });
    state.backup.save()?;
    tell(&app);
    Ok(())
}

/// Asks for a backup, unpacks it beside the library and checks it. The library is not touched yet.
#[tauri::command]
pub async fn restore_pick(
    app: AppHandle,
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
) -> Result<Option<BackupInfo>, String> {
    let mut dialog = app
        .dialog()
        .file()
        .set_parent(&window)
        .add_filter("Backups", &["zip"]);
    if let Some(folder) = state.backup.view().folder {
        dialog = dialog.set_directory(folder);
    }
    let lib = state.lib.clone();
    blocking(move || {
        let Some(path) = dialog.blocking_pick_file().and_then(|p| p.into_path().ok()) else {
            return Ok(None);
        };
        lib.stage_restore(&path, &|| true).map(Some).map_err(err)
    })
    .await
}

/// Starts the app again, which puts the checked backup in place.
#[tauri::command]
pub fn restore_start(app: AppHandle, state: State<'_, AppState>) {
    state.backup.cancel();
    app.restart();
}

#[tauri::command]
pub async fn restore_drop(state: State<'_, AppState>) -> Result<(), String> {
    let lib = state.lib.clone();
    blocking(move || lib.drop_restore().map_err(err)).await
}

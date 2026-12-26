//! Atlas Archive desktop shell. Thin commands over `archive-library`. Each command
//! runs on a blocking thread; imports run on one worker thread, which reports
//! progress with `import-progress` and ends with `library-changed`.

// The window is a release app on Windows: no console.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use archive_library::{
    Decision, FandomRow, FicDetail, FicPatch, FicSummary, ImportProgress, ItemRef, Library,
    LibraryInfo, PassageItem, ReadingStatus,
};
use serde_json::json;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;

/// One queued import.
struct ImportJob {
    id: u64,
    paths: Vec<PathBuf>,
    cancel: Arc<AtomicBool>,
}

pub struct AppState {
    lib: Arc<Library>,
    jobs: Arc<Mutex<HashMap<u64, Arc<AtomicBool>>>>,
    next_job: AtomicU64,
    queue: Mutex<mpsc::Sender<ImportJob>>,
}

fn changed(app: &AppHandle) {
    let _ = app.emit("library-changed", json!({}));
}

/// Runs blocking library work off the UI thread.
async fn run<T, F>(f: F) -> Result<T, String>
where
    F: FnOnce() -> Result<T, String> + Send + 'static,
    T: Send + 'static,
{
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| e.to_string())?
}

fn err(e: archive_library::Error) -> String {
    e.to_string()
}

#[tauri::command]
async fn list_fics(state: State<'_, AppState>) -> Result<Vec<FicSummary>, String> {
    let lib = state.lib.clone();
    run(move || lib.list_fics().map_err(err)).await
}

#[tauri::command]
async fn get_fic(state: State<'_, AppState>, id: i64) -> Result<FicDetail, String> {
    let lib = state.lib.clone();
    run(move || lib.get_fic(id).map_err(err)).await
}

#[tauri::command]
async fn update_fic(
    app: AppHandle,
    state: State<'_, AppState>,
    id: i64,
    patch: FicPatch,
) -> Result<FicDetail, String> {
    let lib = state.lib.clone();
    let out = run(move || lib.update_fic(id, patch).map_err(err)).await?;
    changed(&app);
    Ok(out)
}

#[tauri::command]
async fn set_reading_status(
    app: AppHandle,
    state: State<'_, AppState>,
    ids: Vec<i64>,
    status: ReadingStatus,
) -> Result<(), String> {
    let lib = state.lib.clone();
    run(move || lib.set_reading_status(&ids, status).map_err(err)).await?;
    changed(&app);
    Ok(())
}

#[tauri::command]
async fn remove_fic(app: AppHandle, state: State<'_, AppState>, id: i64) -> Result<(), String> {
    let lib = state.lib.clone();
    run(move || lib.remove_fic(id).map_err(err)).await?;
    changed(&app);
    Ok(())
}

#[tauri::command]
async fn put_back_fic(app: AppHandle, state: State<'_, AppState>, id: i64) -> Result<(), String> {
    let lib = state.lib.clone();
    run(move || lib.put_back_fic(id).map_err(err)).await?;
    changed(&app);
    Ok(())
}

#[tauri::command]
async fn list_review(
    state: State<'_, AppState>,
    fic_id: Option<i64>,
) -> Result<Vec<PassageItem>, String> {
    let lib = state.lib.clone();
    run(move || lib.list_review(fic_id).map_err(err)).await
}

#[tauri::command]
async fn list_cuts(state: State<'_, AppState>, fic_id: i64) -> Result<Vec<PassageItem>, String> {
    let lib = state.lib.clone();
    run(move || lib.list_cuts(fic_id).map_err(err)).await
}

#[tauri::command]
async fn answer(
    app: AppHandle,
    state: State<'_, AppState>,
    items: Vec<ItemRef>,
    decision: Decision,
) -> Result<(), String> {
    let lib = state.lib.clone();
    run(move || lib.answer(&items, decision).map_err(err)).await?;
    changed(&app);
    Ok(())
}

#[tauri::command]
async fn accept_guesses(
    app: AppHandle,
    state: State<'_, AppState>,
    items: Vec<ItemRef>,
) -> Result<(), String> {
    let lib = state.lib.clone();
    run(move || lib.accept_guesses(&items).map_err(err)).await?;
    changed(&app);
    Ok(())
}

#[tauri::command]
async fn undo_last_answer(app: AppHandle, state: State<'_, AppState>) -> Result<bool, String> {
    let lib = state.lib.clone();
    let undone = run(move || lib.undo_last_answer().map_err(err)).await?;
    changed(&app);
    Ok(undone)
}

#[tauri::command]
async fn list_fandoms(state: State<'_, AppState>) -> Result<Vec<FandomRow>, String> {
    let lib = state.lib.clone();
    run(move || lib.list_fandoms().map_err(err)).await
}

#[tauri::command]
async fn set_fandom_colour(
    app: AppHandle,
    state: State<'_, AppState>,
    id: i64,
    colour: String,
) -> Result<(), String> {
    let lib = state.lib.clone();
    run(move || lib.set_fandom_colour(id, &colour).map_err(err)).await?;
    changed(&app);
    Ok(())
}

#[tauri::command]
async fn rename_fandom(
    app: AppHandle,
    state: State<'_, AppState>,
    id: i64,
    name: String,
) -> Result<Vec<FandomRow>, String> {
    let lib = state.lib.clone();
    let rows = run(move || lib.rename_fandom(id, &name).map_err(err)).await?;
    changed(&app);
    Ok(rows)
}

/// Queues an import on the worker thread and returns its job number at once.
#[tauri::command]
async fn import_paths(state: State<'_, AppState>, paths: Vec<String>) -> Result<u64, String> {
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
fn cancel_import(state: State<'_, AppState>, job: u64) -> Result<(), String> {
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

#[tauri::command]
async fn use_newer_copy(
    app: AppHandle,
    state: State<'_, AppState>,
    token: String,
) -> Result<(), String> {
    let lib = state.lib.clone();
    run(move || lib.use_newer_copy(&token).map_err(err)).await?;
    changed(&app);
    Ok(())
}

#[tauri::command]
async fn discard_newer_copy(
    app: AppHandle,
    state: State<'_, AppState>,
    token: String,
) -> Result<(), String> {
    let lib = state.lib.clone();
    run(move || lib.discard_newer_copy(&token).map_err(err)).await?;
    changed(&app);
    Ok(())
}

#[tauri::command]
async fn export_fic(state: State<'_, AppState>, id: i64, dest_path: String) -> Result<(), String> {
    let lib = state.lib.clone();
    run(move || lib.export_fic(id, PathBuf::from(dest_path)).map_err(err)).await
}

#[tauri::command]
async fn open_fic(app: AppHandle, state: State<'_, AppState>, id: i64) -> Result<(), String> {
    let lib = state.lib.clone();
    let path = run(move || lib.reading_copy(id).map_err(err)).await?;
    app.opener()
        .open_path(path.to_string_lossy().into_owned(), None::<String>)
        .map_err(|e| format!("The book could not be opened: {e}"))
}

#[tauri::command]
async fn open_source(app: AppHandle, state: State<'_, AppState>, id: i64) -> Result<(), String> {
    let lib = state.lib.clone();
    let url = run(move || lib.source_url(id).map_err(err)).await?;
    let url =
        url.ok_or_else(|| "This book has no web page on AO3 or FF.net to open.".to_string())?;
    app.opener()
        .open_url(url, None::<String>)
        .map_err(|e| format!("The web page could not be opened: {e}"))
}

#[tauri::command]
async fn library_info(state: State<'_, AppState>) -> Result<LibraryInfo, String> {
    let lib = state.lib.clone();
    run(move || lib.library_info().map_err(err)).await
}

/// Asks for files (or a folder) to import. None when the person cancels.
#[tauri::command]
async fn pick_import_paths(
    app: AppHandle,
    window: tauri::WebviewWindow,
    folder: bool,
) -> Result<Option<Vec<String>>, String> {
    run(move || {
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

/// Asks where to save a clean copy. None when the person cancels.
#[tauri::command]
async fn pick_export_path(
    app: AppHandle,
    window: tauri::WebviewWindow,
    suggested: String,
) -> Result<Option<String>, String> {
    run(move || {
        let picked = app
            .dialog()
            .file()
            .set_parent(&window)
            .set_file_name(&suggested)
            .add_filter("EPUB", &["epub"])
            .blocking_save_file();
        Ok(picked.map(|p| p.to_string()))
    })
    .await
}

fn start_import_worker(
    app: AppHandle,
    lib: Arc<Library>,
    jobs: Arc<Mutex<HashMap<u64, Arc<AtomicBool>>>>,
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
            jobs.lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(&job.id);
            changed(&app);
        }
    });
    tx
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.set_focus();
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_window_state::Builder::default().build())
        .setup(|app| {
            let data = app.path().app_data_dir()?;
            let lib = match Library::open(data.join("library")) {
                Ok(lib) => Arc::new(lib),
                Err(e) => {
                    // Without this the program would close with no word of why.
                    let handle = app.handle().clone();
                    app.dialog()
                        .message(format!("The library could not be opened: {e}"))
                        .title("Atlas Archive")
                        .show(move |_| handle.exit(1));
                    return Ok(());
                }
            };
            let jobs = Arc::new(Mutex::new(HashMap::new()));
            let queue = start_import_worker(app.handle().clone(), lib.clone(), jobs.clone());
            app.manage(AppState {
                lib,
                jobs,
                next_job: AtomicU64::new(0),
                queue: Mutex::new(queue),
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            list_fics,
            get_fic,
            update_fic,
            set_reading_status,
            remove_fic,
            put_back_fic,
            list_review,
            list_cuts,
            answer,
            accept_guesses,
            undo_last_answer,
            list_fandoms,
            set_fandom_colour,
            rename_fandom,
            import_paths,
            cancel_import,
            use_newer_copy,
            discard_newer_copy,
            export_fic,
            open_fic,
            open_source,
            library_info,
            pick_import_paths,
            pick_export_path,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Atlas Archive");
}

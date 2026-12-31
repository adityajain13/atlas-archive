//! Fanfiction Archive shell, for desktop and Android. Thin commands over `archive-library`. Each command
//! runs on a blocking thread; imports run on one worker thread, which reports
//! progress with `import-progress` and ends with `library-changed`.

#[cfg(desktop)]
pub mod browser;
mod checking;
mod fetching;
mod incoming;
#[cfg(desktop)]
mod kobo;
mod reader;
mod site;
mod syncing;
mod typos;
mod wanted;

use archive_library::{
    AnswerPick, Decision, FandomRow, FicDetail, FicPatch, FicSummary, ImportProgress, ItemRef,
    Library, LibraryInfo, PassageItem, ReadingStatus,
};
use serde_json::json;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use tauri::{AppHandle, Emitter, Manager, State};
#[cfg(desktop)]
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;

/// Held while `take_incoming` moves files, so two calls never move the same ones.
static INCOMING_LOCK: Mutex<()> = Mutex::new(());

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
    /// Steps of the pasted fic links. One at a time, so the pacing holds across fics.
    fetcher: Arc<Mutex<archive_fetch::Fetcher>>,
    /// Checks of fics already in the library, kept current.
    checks: checking::Shared,
    /// The Kobo watch and copy state. The Kobo is a PC feature only.
    #[cfg(desktop)]
    kobo: Arc<kobo::Shared>,
}

pub(crate) fn changed(app: &AppHandle) {
    let _ = app.emit("library-changed", json!({}));
}

/// Runs blocking library work off the UI thread.
pub(crate) async fn blocking<T, F>(f: F) -> Result<T, String>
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
    blocking(move || lib.list_fics().map_err(err)).await
}

#[tauri::command]
async fn get_fic(state: State<'_, AppState>, id: i64) -> Result<FicDetail, String> {
    let lib = state.lib.clone();
    blocking(move || lib.get_fic(id).map_err(err)).await
}

#[tauri::command]
async fn update_fic(
    app: AppHandle,
    state: State<'_, AppState>,
    id: i64,
    patch: FicPatch,
) -> Result<FicDetail, String> {
    let lib = state.lib.clone();
    let out = blocking(move || lib.update_fic(id, patch).map_err(err)).await?;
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
    blocking(move || lib.set_reading_status(&ids, status).map_err(err)).await?;
    changed(&app);
    Ok(())
}

#[tauri::command]
async fn remove_fic(app: AppHandle, state: State<'_, AppState>, id: i64) -> Result<(), String> {
    let lib = state.lib.clone();
    blocking(move || lib.remove_fic(id).map_err(err)).await?;
    changed(&app);
    Ok(())
}

/// Deletes a removed fic for good.
#[tauri::command]
async fn delete_fic(app: AppHandle, state: State<'_, AppState>, id: i64) -> Result<(), String> {
    let lib = state.lib.clone();
    blocking(move || lib.delete_fic(id).map_err(err)).await?;
    changed(&app);
    Ok(())
}

#[tauri::command]
async fn put_back_fic(app: AppHandle, state: State<'_, AppState>, id: i64) -> Result<(), String> {
    let lib = state.lib.clone();
    blocking(move || lib.put_back_fic(id).map_err(err)).await?;
    changed(&app);
    Ok(())
}

#[tauri::command]
async fn list_review(
    state: State<'_, AppState>,
    fic_id: Option<i64>,
) -> Result<Vec<PassageItem>, String> {
    let lib = state.lib.clone();
    blocking(move || lib.list_review(fic_id).map_err(err)).await
}

#[tauri::command]
async fn list_cuts(state: State<'_, AppState>, fic_id: i64) -> Result<Vec<PassageItem>, String> {
    let lib = state.lib.clone();
    blocking(move || lib.list_cuts(fic_id).map_err(err)).await
}

#[tauri::command]
async fn answer(
    app: AppHandle,
    state: State<'_, AppState>,
    items: Vec<ItemRef>,
    decision: Decision,
) -> Result<(), String> {
    let lib = state.lib.clone();
    blocking(move || lib.answer(&items, decision).map_err(err)).await?;
    changed(&app);
    Ok(())
}

#[tauri::command]
async fn answer_each(
    app: AppHandle,
    state: State<'_, AppState>,
    picks: Vec<AnswerPick>,
) -> Result<(), String> {
    let lib = state.lib.clone();
    blocking(move || lib.answer_each(&picks).map_err(err)).await?;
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
    blocking(move || lib.accept_guesses(&items).map_err(err)).await?;
    changed(&app);
    Ok(())
}

#[tauri::command]
async fn undo_last_answer(app: AppHandle, state: State<'_, AppState>) -> Result<bool, String> {
    let lib = state.lib.clone();
    let undone = blocking(move || lib.undo_last_answer().map_err(err)).await?;
    changed(&app);
    Ok(undone)
}

#[tauri::command]
async fn list_fandoms(state: State<'_, AppState>) -> Result<Vec<FandomRow>, String> {
    let lib = state.lib.clone();
    blocking(move || lib.list_fandoms().map_err(err)).await
}

#[tauri::command]
async fn set_fandom_colour(
    app: AppHandle,
    state: State<'_, AppState>,
    id: i64,
    colour: String,
) -> Result<(), String> {
    let lib = state.lib.clone();
    blocking(move || lib.set_fandom_colour(id, &colour).map_err(err)).await?;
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
    let rows = blocking(move || lib.rename_fandom(id, &name).map_err(err)).await?;
    changed(&app);
    Ok(rows)
}

#[tauri::command]
async fn merge_fandoms(
    app: AppHandle,
    state: State<'_, AppState>,
    ids: Vec<i64>,
    name: String,
) -> Result<Vec<FandomRow>, String> {
    let lib = state.lib.clone();
    let rows = blocking(move || lib.merge_fandoms(&ids, &name).map_err(err)).await?;
    changed(&app);
    Ok(rows)
}

#[tauri::command]
async fn unmerge_fandom(
    app: AppHandle,
    state: State<'_, AppState>,
    name: String,
) -> Result<Vec<FandomRow>, String> {
    let lib = state.lib.clone();
    let rows = blocking(move || lib.unmerge_fandom(&name).map_err(err)).await?;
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
    blocking(move || lib.use_newer_copy(&token).map_err(err)).await?;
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
    blocking(move || lib.discard_newer_copy(&token).map_err(err)).await?;
    changed(&app);
    Ok(())
}

#[tauri::command]
async fn export_fic(state: State<'_, AppState>, id: i64, dest_path: String) -> Result<(), String> {
    let lib = state.lib.clone();
    blocking(move || lib.export_fic(id, PathBuf::from(dest_path)).map_err(err)).await
}

#[tauri::command]
async fn open_fic(app: AppHandle, state: State<'_, AppState>, id: i64) -> Result<(), String> {
    let lib = state.lib.clone();
    let path = blocking(move || lib.reading_copy(id).map_err(err)).await?;
    app.opener()
        .open_path(path.to_string_lossy().into_owned(), None::<String>)
        .map_err(|e| format!("The book could not be opened: {e}"))
}

#[tauri::command]
async fn open_source(app: AppHandle, state: State<'_, AppState>, id: i64) -> Result<(), String> {
    let lib = state.lib.clone();
    let url = blocking(move || lib.source_url(id).map_err(err)).await?;
    let url =
        url.ok_or_else(|| "This book has no web page on AO3 or FF.net to open.".to_string())?;
    app.opener()
        .open_url(url, None::<String>)
        .map_err(|e| format!("The web page could not be opened: {e}"))
}

#[tauri::command]
async fn library_info(state: State<'_, AppState>) -> Result<LibraryInfo, String> {
    let lib = state.lib.clone();
    blocking(move || lib.library_info().map_err(err)).await
}

/// Asks for files (or a folder) to import. None when the person cancels.
#[cfg(desktop)]
#[tauri::command]
async fn pick_import_paths(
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
async fn pick_import_paths(folder: bool) -> Result<Option<Vec<String>>, String> {
    let _ = folder;
    Ok(None)
}

/// Asks where to save a clean copy. None when the person cancels.
#[cfg(desktop)]
#[tauri::command]
async fn pick_export_path(
    app: AppHandle,
    window: tauri::WebviewWindow,
    suggested: String,
) -> Result<Option<String>, String> {
    blocking(move || {
        let (kind, ext) = if suggested.ends_with(".zip") {
            ("Zip", "zip")
        } else {
            ("EPUB", "epub")
        };
        let picked = app
            .dialog()
            .file()
            .set_parent(&window)
            .set_file_name(&suggested)
            .add_filter(kind, &[ext])
            .blocking_save_file();
        Ok(picked.map(|p| p.to_string()))
    })
    .await
}

/// Asks where to save a clean copy. On the phone there is no such picker, so this answers None.
#[cfg(not(desktop))]
#[tauri::command]
async fn pick_export_path(suggested: String) -> Result<Option<String>, String> {
    let _ = suggested;
    Ok(None)
}

/// Takes the files the phone shell has copied in and returns their paths. Empty when there are none.
#[tauri::command]
async fn take_incoming(app: AppHandle) -> Result<Vec<String>, String> {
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

/// Writes the Review answers to a file: where the person chose, or on the phone into the cache,
/// where the save screen takes it from. Returns the path.
#[tauri::command]
async fn export_answers(
    app: AppHandle,
    state: State<'_, AppState>,
    dest_path: Option<String>,
) -> Result<String, String> {
    let lib = state.lib.clone();
    let cache = app.path().app_cache_dir().map_err(|e| e.to_string())?;
    blocking(move || {
        let dest = match dest_path {
            Some(p) => PathBuf::from(p),
            None => {
                let dir = cache.join("open");
                std::fs::create_dir_all(&dir)
                    .map_err(|e| format!("The file could not be made: {e}"))?;
                dir.join("answers.zip")
            }
        };
        lib.export_answers(&dest).map_err(err)?;
        Ok(dest.to_string_lossy().into_owned())
    })
    .await
}

/// Copies a fic's reading copy into the cache, where the phone can open or share it, and returns the path.
#[tauri::command]
async fn make_copy(app: AppHandle, state: State<'_, AppState>, id: i64) -> Result<String, String> {
    let lib = state.lib.clone();
    let cache = app.path().app_cache_dir().map_err(|e| e.to_string())?;
    blocking(move || {
        let src = lib.reading_copy(id).map_err(err)?;
        let name = src
            .file_name()
            .ok_or_else(|| "The book has no file name.".to_string())?;
        let dir = cache.join("open");
        std::fs::create_dir_all(&dir).map_err(|e| format!("The copy could not be made: {e}"))?;
        let dest = dir.join(name);
        std::fs::copy(&src, &dest).map_err(|e| format!("The copy could not be made: {e}"))?;
        Ok(dest.to_string_lossy().into_owned())
    })
    .await
}

/// Makes old books' typo fixes again under the current rules, a little after start so the
/// window is up first. The page is told at most every 5 seconds while it runs, and at the end.
/// Then it looks now and then whether books wait again: the choice about Canadian spelling
/// can change here or come with a sync.
fn start_fix_refresh(app: AppHandle, lib: Arc<Library>) {
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_secs(15));
        let cancel = AtomicBool::new(false);
        let last = std::cell::Cell::new(None::<std::time::Instant>);
        // How far the recheck is. `total` is 0 when none runs.
        let show = |done: usize, total: usize| {
            let _ = app.emit("recheck-progress", json!({ "done": done, "total": total }));
        };
        let tell = |done: usize, total: usize| {
            show(done, total);
            let due = last.get().is_none_or(|t| t.elapsed().as_secs() >= 5);
            if due {
                changed(&app);
                last.set(Some(std::time::Instant::now()));
            }
        };
        loop {
            if lib.fixes_wait().unwrap_or(false) {
                if let Err(e) = lib.refresh_fixes(&cancel, &tell) {
                    eprintln!("Typo fixes could not be refreshed: {e}");
                }
                show(0, 0);
                changed(&app);
            }
            std::thread::sleep(std::time::Duration::from_secs(3));
        }
    });
}

fn start_import_worker(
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

/// Builds and runs the app. The desktop entry point in main.rs and the Android build both call this.
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default();
    // Desktop only: a second launch hands over to the first window, which keeps its own position and size.
    #[cfg(desktop)]
    let builder = builder
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            // Links from the browser wait in a folder. The page takes them without coming forward.
            if args.iter().any(|a| a == browser::LINKS_ARG) {
                let _ = app.emit("links-waiting", json!({}));
            } else if !args.iter().any(|a| a == "--hidden") {
                syncing::show_main(app);
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec!["--hidden"]),
        ))
        .plugin(
            tauri_plugin_window_state::Builder::default()
                // Whether the window shows is decided at start, not by how it was last time.
                .with_state_flags(
                    tauri_plugin_window_state::StateFlags::all()
                        & !tauri_plugin_window_state::StateFlags::VISIBLE,
                )
                .build(),
        );
    builder
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let data = app.path().app_data_dir()?;
            let incoming_root = app.path().app_cache_dir()?.join("incoming");
            let lib = match syncing::open_library(&data.join("library")) {
                Ok(lib) => lib,
                Err(e) => {
                    #[cfg(desktop)]
                    {
                        // Without this the program would close with no word of why.
                        let handle = app.handle().clone();
                        app.dialog()
                            .message(format!("The library could not be opened: {e}"))
                            .title("Fanfiction Archive")
                            .show(move |_| handle.exit(1));
                        return Ok(());
                    }
                    #[cfg(not(desktop))]
                    return Err(e.to_string().into());
                }
            };
            // A job folder left by a run that ended early is not needed any more.
            let _ = incoming::clear_leftover_jobs(&incoming_root);
            // Copies made for opening and sharing are made again when needed.
            if let Ok(cache) = app.path().app_cache_dir() {
                let _ = std::fs::remove_dir_all(cache.join("open"));
            }
            let jobs = Arc::new(Mutex::new(HashMap::new()));
            let fetch_seed = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos() as u64)
                .unwrap_or(1);
            let fetcher = archive_fetch::Fetcher::new(
                data.join("fetching"),
                incoming_root.clone(),
                fetch_seed,
            );
            let queue = start_import_worker(
                app.handle().clone(),
                lib.clone(),
                jobs.clone(),
                incoming_root,
            );
            let sync = syncing::SyncApp::new(app.handle().clone(), lib.clone(), data.join("sync"));
            let checks = Arc::new(Mutex::new(checking::CheckState::new(
                data.join("checking"),
                fetch_seed,
            )));
            #[cfg(desktop)]
            checking::start_clock(app.handle().clone());
            #[cfg(desktop)]
            let kobo = kobo::Shared::new();
            #[cfg(desktop)]
            kobo::start_watch(app.handle().clone(), lib.clone(), kobo.clone());
            start_fix_refresh(app.handle().clone(), lib.clone());
            app.manage(AppState {
                lib,
                jobs,
                next_job: AtomicU64::new(0),
                queue: Mutex::new(queue),
                fetcher: Arc::new(Mutex::new(fetcher)),
                checks,
                #[cfg(desktop)]
                kobo,
            });
            app.manage(sync);
            #[cfg(desktop)]
            {
                let sync = app.state::<syncing::SyncApp>();
                if let Err(e) = syncing::install_tray(app.handle()) {
                    eprintln!("The tray icon could not be made: {e}");
                }
                syncing::start_at_launch(&sync);
                if let Err(e) = browser::register(&data) {
                    eprintln!("The browser extension could not be let in: {e}");
                }
                syncing::hide_on_close(app.handle());
                // Started with Windows or by the browser: the window stays in the tray.
                if !std::env::args().any(|a| a == "--hidden") {
                    syncing::show_main(app.handle());
                }
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            checking::checks_due,
            checking::check_now,
            checking::check_page,
            checking::check_failed,
            list_fics,
            get_fic,
            update_fic,
            set_reading_status,
            remove_fic,
            put_back_fic,
            delete_fic,
            list_review,
            list_cuts,
            answer,
            answer_each,
            accept_guesses,
            undo_last_answer,
            list_fandoms,
            set_fandom_colour,
            rename_fandom,
            merge_fandoms,
            unmerge_fandom,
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
            take_incoming,
            make_copy,
            export_answers,
            fetching::parse_links,
            fetching::fetch_begin,
            fetching::fetch_page,
            fetching::fetch_drop,
            fetching::read_summary,
            fetching::read_list,
            reader::reader_open,
            reader::reader_chapter,
            reader::reader_save_spot,
            reader::reader_search,
            reader::bookmark_add,
            reader::bookmark_update,
            reader::bookmark_remove,
            reader::fonts_list,
            reader::fonts_add,
            reader::fonts_remove,
            reader::pick_font_paths,
            site::site_open,
            site::site_read,
            site::site_read_list,
            site::site_show,
            site::site_close,
            #[cfg(desktop)]
            browser::take_links,
            syncing::app_ready,
            syncing::sync_state,
            syncing::sync_now,
            syncing::sync_forget,
            syncing::sync_answer_removal,
            syncing::sync_set_device_name,
            syncing::sync_start_pairing,
            syncing::sync_stop_pairing,
            syncing::sync_set_start_with_windows,
            syncing::sync_find,
            syncing::sync_pair,
            wanted::wanted_list,
            wanted::wanted_add,
            wanted::wanted_next,
            wanted::wanted_done,
            wanted::wanted_failed,
            wanted::wanted_link,
            wanted::wanted_use_pdf,
            wanted::wanted_remove,
            wanted::found_elsewhere,
            wanted::wanted_retry,
            wanted::open_url,
            typos::fixes_list,
            typos::fixes_answer,
            typos::edit_sentence_at,
            typos::edit_save,
            typos::edit_everywhere,
            typos::edit_cut,
            typos::edit_remove,
            typos::fix_edit,
            typos::spelling,
            typos::spelling_set,
            #[cfg(desktop)]
            kobo::kobo_state,
            #[cfg(desktop)]
            kobo::kobo_sync,
            #[cfg(desktop)]
            kobo::kobo_cancel,
        ])
        .build(tauri::generate_context!())
        .expect("error while building Fanfiction Archive")
        .run(|app, event| {
            // Exit asks a running Kobo copy to stop before its next book.
            #[cfg(desktop)]
            if let tauri::RunEvent::Exit = event {
                app.state::<AppState>().kobo.cancel();
            }
            #[cfg(not(desktop))]
            let _ = (app, event);
        });
}

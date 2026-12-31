//! Fanfiction Archive shell, for desktop and Android. Thin commands over `archive-library`. Each command
//! runs on a blocking thread; imports run on one worker thread, which reports
//! progress with `import-progress` and ends with `library-changed`.

#[cfg(desktop)]
mod backup;
#[cfg(desktop)]
pub mod browser;
mod checking;
mod fandoms;
mod fetching;
mod fics;
mod importing;
mod incoming;
#[cfg(desktop)]
mod kobo;
mod listen;
mod reader;
mod review;
mod search;
mod site;
mod syncing;
mod typos;
mod wanted;

use archive_library::Library;
use serde_json::json;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64};
use std::sync::{mpsc, Arc, Mutex};
use tauri::{AppHandle, Emitter, Manager};
#[cfg(desktop)]
use tauri_plugin_dialog::DialogExt;

pub struct AppState {
    lib: Arc<Library>,
    jobs: Arc<Mutex<HashMap<u64, Arc<AtomicBool>>>>,
    next_job: AtomicU64,
    queue: Mutex<mpsc::Sender<importing::ImportJob>>,
    /// Steps of the pasted fic links. One at a time, so the pacing holds across fics.
    fetcher: Arc<Mutex<archive_fetch::Fetcher>>,
    /// Checks of fics already in the library, kept current.
    checks: checking::Shared,
    /// The number of the library search that runs. Another number ends it.
    searching: Arc<AtomicU64>,
    #[cfg(desktop)]
    backup: Arc<backup::Shared>,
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
            // A backup that was checked takes the library's place before it is opened.
            #[cfg(desktop)]
            if let Err(e) = archive_library::finish_restore(&data.join("library")) {
                eprintln!("The backup could not be put in place: {e}");
            }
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
            let fetch_seed = archive_library::dates::now_nanos() as u64;
            let fetcher = archive_fetch::Fetcher::new(
                data.join("fetching"),
                incoming_root.clone(),
                fetch_seed,
            );
            let queue = importing::start_import_worker(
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
            #[cfg(desktop)]
            let backup = backup::Shared::new(data.join("backup.json"));
            #[cfg(desktop)]
            backup::start_clock(app.handle().clone(), lib.clone(), backup.clone());
            typos::start_fix_refresh(app.handle().clone(), lib.clone());
            app.manage(AppState {
                lib,
                jobs,
                next_job: AtomicU64::new(0),
                queue: Mutex::new(queue),
                fetcher: Arc::new(Mutex::new(fetcher)),
                checks,
                searching: Arc::new(AtomicU64::new(0)),
                #[cfg(desktop)]
                backup,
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
            fics::list_fics,
            fics::get_fic,
            fics::update_fic,
            fics::set_reading_status,
            fics::remove_fic,
            fics::put_back_fic,
            fics::delete_fic,
            fics::shelve,
            fics::rename_shelf,
            search::search_all,
            listen::listen_prepare,
            listen::voice_unpack,
            review::list_review,
            review::list_cuts,
            review::answer,
            review::answer_each,
            review::accept_guesses,
            review::undo_last_answer,
            fandoms::list_fandoms,
            fandoms::set_fandom_colour,
            fandoms::rename_fandom,
            fandoms::merge_fandoms,
            fandoms::unmerge_fandom,
            importing::import_paths,
            importing::cancel_import,
            fics::use_newer_copy,
            fics::discard_newer_copy,
            fics::export_fic,
            fics::open_fic,
            fics::open_source,
            importing::pick_import_paths,
            fics::pick_export_path,
            importing::take_incoming,
            fics::make_copy,
            review::export_answers,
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
            backup::backup_state,
            #[cfg(desktop)]
            backup::backup_now,
            #[cfg(desktop)]
            backup::backup_pick_folder,
            #[cfg(desktop)]
            backup::backup_off,
            #[cfg(desktop)]
            backup::restore_pick,
            #[cfg(desktop)]
            backup::restore_start,
            #[cfg(desktop)]
            backup::restore_drop,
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
                let state = app.state::<AppState>();
                state.kobo.cancel();
                state.backup.cancel();
            }
            #[cfg(not(desktop))]
            let _ = (app, event);
        });
}

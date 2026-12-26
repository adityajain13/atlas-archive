//! Tauri glue: the two windows, the commands the main window calls, and the page poll.
//! The logic lives in `link`, `nav`, `page` and `state`; this file only moves data between them.

use crate::link::{self, FicLink};
use crate::nav;
use crate::page;
use crate::state::{Download, RowView, Store, LINE_GONE};
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::webview::{DownloadEvent, PageLoadEvent};
use tauri::{AppHandle, Emitter, EventTarget, Manager, Url, WebviewUrl, WebviewWindowBuilder};

pub const MAIN_LABEL: &str = "main";
pub const SITE_LABEL: &str = "site";
const ROWS_EVENT: &str = "rows";
const DOWNLOAD_FILE: &str = "link-test-download.epub";
const POLL_EVERY: Duration = Duration::from_secs(2);
const POLL_LIMIT: Duration = Duration::from_secs(5 * 60);
/// The script the site window runs on each poll. It only reads.
const READ_PAGE_JS: &str = include_str!("read_page.js");

/// App state shared by the commands, the window callbacks and the poll threads.
pub struct Shared {
    store: Mutex<Store>,
    started: Instant,
    cache_dir: PathBuf,
}

impl Shared {
    pub fn new(cache_dir: PathBuf) -> Shared {
        Shared {
            store: Mutex::new(Store::new()),
            started: Instant::now(),
            cache_dir,
        }
    }

    fn now(&self) -> u64 {
        self.started.elapsed().as_millis() as u64
    }

    /// Runs `f` with the store locked. Never call a window method inside `f`.
    fn with<T>(&self, f: impl FnOnce(&mut Store) -> T) -> T {
        let mut guard = self.store.lock().unwrap_or_else(|p| p.into_inner());
        f(&mut guard)
    }
}

fn publish(app: &AppHandle, rows: Vec<RowView>) {
    let _ = app.emit_to(EventTarget::labeled(MAIN_LABEL), ROWS_EVENT, rows);
}

/// Shows `url` in the site window, creating the window the first time.
fn show_in_site(app: &AppHandle, url: Url) -> Result<(), String> {
    if let Some(window) = app.get_webview_window(SITE_LABEL) {
        window.navigate(url).map_err(|e| e.to_string())?;
        let _ = window.set_focus();
        return Ok(());
    }
    let shared = app.state::<Shared>();
    let cache_dir = shared.cache_dir.clone();
    let data_dir = app
        .path()
        .app_local_data_dir()
        .map_err(|e| e.to_string())?
        .join("site-data");

    let nav_app = app.clone();
    let page_app = app.clone();
    let download_app = app.clone();
    WebviewWindowBuilder::new(app, SITE_LABEL, WebviewUrl::External(url))
        .title("Atlas Archive link test: site")
        .inner_size(1000.0, 800.0)
        .data_directory(data_dir)
        .on_navigation(move |url| {
            if nav::allowed_navigation(url) {
                return true;
            }
            let shared = nav_app.state::<Shared>();
            let rows = shared.with(|s| if s.note_jump() { Some(s.views()) } else { None });
            if let Some(rows) = rows {
                publish(&nav_app, rows);
            }
            false
        })
        .on_page_load(move |_window, payload| {
            if !matches!(payload.event(), PageLoadEvent::Finished) {
                return;
            }
            let shared = page_app.state::<Shared>();
            let generation = shared.with(|s| s.start_page());
            start_poll(page_app.clone(), generation);
        })
        .on_download(move |_webview, event| match event {
            DownloadEvent::Requested { url, destination } => {
                let shared = download_app.state::<Shared>();
                let now = shared.now();
                let allowed = shared.with(|s| s.gate_download(&url, now).is_some());
                if !allowed {
                    return false;
                }
                let _ = fs::create_dir_all(&cache_dir);
                let path = cache_dir.join(DOWNLOAD_FILE);
                let _ = fs::remove_file(&path);
                *destination = path;
                true
            }
            DownloadEvent::Finished { path, success, .. } => {
                let result = finish_download_file(path.as_deref(), success);
                let shared = download_app.state::<Shared>();
                shared.with(|s| s.finish_download(result));
                let rows = shared.with(|s| s.views());
                publish(&download_app, rows);
                true
            }
            _ => true,
        })
        .build()
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// Reads the saved EPUB, cleans it, and deletes the file. Returns the counts or the reason.
fn finish_download_file(path: Option<&std::path::Path>, success: bool) -> Download {
    let Some(path) = path else {
        return Download::Failed("No file was saved.");
    };
    let result = if !success {
        Download::Failed("The browser reported a failed transfer.")
    } else {
        match fs::read(path) {
            Ok(bytes) => match archive_core::clean(
                &bytes,
                &archive_core::Options::default(),
                &archive_core::Answers::default(),
            ) {
                Ok(cleaned) => Download::Cleaned {
                    cut: cleaned.report.count(archive_core::report::Outcome::Cut),
                    review: cleaned.report.count(archive_core::report::Outcome::Review),
                },
                Err(_) => Download::Failed("The file was not a readable EPUB."),
            },
            Err(_) => Download::Failed("The saved file could not be read."),
        }
    };
    let _ = fs::remove_file(path);
    result
}

/// Reads the site window every 2 seconds until the page is a fic, the poll is stale,
/// the window is gone, or 5 minutes pass.
fn start_poll(app: AppHandle, generation: u64) {
    std::thread::spawn(move || {
        let started = Instant::now();
        loop {
            let shared = app.state::<Shared>();
            if started.elapsed() >= POLL_LIMIT {
                let rows = shared.with(|s| {
                    s.timed_out(generation);
                    s.views()
                });
                publish(&app, rows);
                break;
            }
            let wanted = shared.with(|s| s.poll_wanted(generation));
            if !wanted {
                break;
            }
            let Some(window) = app.get_webview_window(SITE_LABEL) else {
                break;
            };
            let script = format!(
                "(function () {{\n{READ_PAGE_JS}\nreturn readPage(document, location.href);\n}})()"
            );
            let callback_app = app.clone();
            if window
                .eval_with_callback(script, move |json| {
                    on_poll_result(&callback_app, generation, &json)
                })
                .is_err()
            {
                break;
            }
            std::thread::sleep(POLL_EVERY);
        }
    });
}

fn on_poll_result(app: &AppHandle, generation: u64, json: &str) {
    let parsed = page::parse(json);
    let shared = app.state::<Shared>();
    let now = shared.now();
    let rows = shared.with(|s| {
        if s.observe(generation, &parsed, now) {
            Some(s.views())
        } else {
            None
        }
    });
    if let Some(rows) = rows {
        publish(app, rows);
    }
}

fn parse_for_open(input: &str) -> Result<FicLink, String> {
    link::parse_fic_link(input).map_err(str::to_string)
}

#[tauri::command]
pub async fn open_link(app: AppHandle, input: String) -> Result<u64, String> {
    let link = parse_for_open(&input)?;
    let shared = app.state::<Shared>();
    let now = shared.now();
    let row_id = shared.with(|s| s.open(&link, now));
    publish(&app, shared.with(|s| s.views()));
    show_in_site(&app, link.url.clone())?;
    Ok(row_id)
}

#[tauri::command]
pub async fn download_epub(app: AppHandle, row_id: u64) -> Result<(), String> {
    let shared = app.state::<Shared>();
    let now = shared.now();
    let url = shared
        .with(|s| s.press_download(row_id, now))
        .map_err(str::to_string)?;
    let window = app
        .get_webview_window(SITE_LABEL)
        .ok_or_else(|| "The site window is closed. Press Open first.".to_string())?;
    window.navigate(url).map_err(|e| e.to_string())?;
    publish(&app, shared.with(|s| s.views()));
    Ok(())
}

#[tauri::command]
pub async fn next_chapter(app: AppHandle, row_id: u64) -> Result<(), String> {
    let shared = app.state::<Shared>();
    let now = shared.now();
    let (host, number, chapter) = shared
        .with(|s| s.press_next(row_id, now))
        .map_err(str::to_string)?;
    let url = Url::parse(&format!("https://{host}/s/{number}/{chapter}/"))
        .map_err(|_| LINE_GONE.to_string())?;
    publish(&app, shared.with(|s| s.views()));
    show_in_site(&app, url)
}

#[tauri::command]
pub fn get_rows(app: AppHandle) -> Vec<RowView> {
    app.state::<Shared>().with(|s| s.views())
}

#[tauri::command]
pub fn results_text(app: AppHandle) -> String {
    let version = app.package_info().version.to_string();
    let webview = tauri::webview_version().unwrap_or_else(|e| format!("unknown ({e})"));
    app.state::<Shared>()
        .with(|s| s.results_text(&version, &webview))
}

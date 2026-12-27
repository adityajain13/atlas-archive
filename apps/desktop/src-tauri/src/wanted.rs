//! Commands for the wanted list: the fics still to get. The queue itself lives in the
//! library (archive-library wanted.rs). Rust keeps the sites that answered "blocked" resting
//! for an hour, and tells the page whenever the list changes.

use crate::{blocking, changed, AppState};
use archive_library::{Site as LibSite, Wanted};
use serde::Serialize;
use serde_json::json;
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, State};

/// How long a site that blocked us is passed over.
const REST: Duration = Duration::from_secs(60 * 60);

fn resting() -> &'static Mutex<HashMap<String, Instant>> {
    static RESTING: OnceLock<Mutex<HashMap<String, Instant>>> = OnceLock::new();
    RESTING.get_or_init(|| Mutex::new(HashMap::new()))
}

/// The sites that are resting now. Ones whose rest is over are forgotten.
fn resting_sites() -> Vec<LibSite> {
    let mut map = resting().lock().unwrap_or_else(|e| e.into_inner());
    map.retain(|_, until| *until > Instant::now());
    map.keys().map(|s| LibSite::parse(s)).collect()
}

fn rest_site(site: &str) {
    let mut map = resting().lock().unwrap_or_else(|e| e.into_inner());
    map.insert(site.to_string(), Instant::now() + REST);
}

fn tell(app: &AppHandle) {
    let _ = app.emit("wanted-changed", json!({}));
}

#[derive(Debug, Clone, Serialize)]
pub struct WantedFailed {
    used_pdf: Option<i64>,
}

#[tauri::command]
pub async fn wanted_list(state: State<'_, AppState>) -> Result<Vec<Wanted>, String> {
    let lib = state.lib.clone();
    blocking(move || lib.wanted_list().map_err(|e| e.to_string())).await
}

/// The next fic to fetch. Sites that are resting are passed over.
#[tauri::command]
pub async fn wanted_next(state: State<'_, AppState>) -> Result<Option<Wanted>, String> {
    let lib = state.lib.clone();
    blocking(move || {
        let sites = resting_sites();
        lib.wanted_next(&sites).map_err(|e| e.to_string())
    })
    .await
}

#[tauri::command]
pub async fn wanted_done(
    app: AppHandle,
    state: State<'_, AppState>,
    key: String,
) -> Result<(), String> {
    let lib = state.lib.clone();
    blocking(move || lib.wanted_done(&key).map_err(|e| e.to_string())).await?;
    tell(&app);
    Ok(())
}

/// A fetch failed. `gone` means the site no longer has it; with a PDF kept, the book is
/// made from the PDF and `used_pdf` holds its id. `blocked` rests the fic's site for an hour.
#[tauri::command]
pub async fn wanted_failed(
    app: AppHandle,
    state: State<'_, AppState>,
    key: String,
    reason: String,
    gone: bool,
    blocked: Option<bool>,
) -> Result<WantedFailed, String> {
    if blocked == Some(true) {
        if let Some(site) = key.split('-').next() {
            rest_site(site);
        }
    }
    let lib = state.lib.clone();
    let used_pdf = blocking(move || {
        lib.wanted_failed(&key, &reason, gone)
            .map_err(|e| e.to_string())
    })
    .await?;
    if used_pdf.is_some() {
        changed(&app);
    }
    tell(&app);
    Ok(WantedFailed { used_pdf })
}

#[tauri::command]
pub async fn wanted_link(
    app: AppHandle,
    state: State<'_, AppState>,
    key: String,
    url: String,
) -> Result<Wanted, String> {
    let lib = state.lib.clone();
    let wanted = blocking(move || lib.wanted_link(&key, &url).map_err(|e| e.to_string())).await?;
    tell(&app);
    Ok(wanted)
}

#[tauri::command]
pub async fn wanted_use_pdf(
    app: AppHandle,
    state: State<'_, AppState>,
    key: String,
) -> Result<i64, String> {
    let lib = state.lib.clone();
    let fic_id = blocking(move || lib.wanted_use_pdf(&key).map_err(|e| e.to_string())).await?;
    changed(&app);
    tell(&app);
    Ok(fic_id)
}

#[tauri::command]
pub async fn wanted_remove(
    app: AppHandle,
    state: State<'_, AppState>,
    key: String,
) -> Result<(), String> {
    let lib = state.lib.clone();
    blocking(move || lib.wanted_remove(&key).map_err(|e| e.to_string())).await?;
    tell(&app);
    Ok(())
}

#[tauri::command]
pub async fn wanted_retry(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    let lib = state.lib.clone();
    blocking(move || lib.wanted_retry().map_err(|e| e.to_string())).await?;
    tell(&app);
    Ok(())
}

/// Opens a web link in the browser. Only http and https links are passed on.
#[tauri::command]
pub fn open_url(app: AppHandle, url: String) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    let url = url.trim().to_string();
    let lower = url.to_ascii_lowercase();
    if !(lower.starts_with("https://") || lower.starts_with("http://")) {
        return Err("Only web links can be opened.".into());
    }
    app.opener()
        .open_url(url, None::<String>)
        .map_err(|e| format!("The web page could not be opened: {e}"))
}

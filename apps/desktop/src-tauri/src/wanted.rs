//! Commands for the wanted list: the fics still to get. The queue itself lives in the
//! library (archive-library wanted.rs). The page decides when a site rests; Rust tells it
//! whenever the list changes.

use crate::{blocking, changed, AppState};
use archive_library::{Site as LibSite, Wanted};
use serde::{Deserialize, Serialize};
use serde_json::json;
use tauri::{AppHandle, Emitter, State};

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

/// A fic chosen from a person's own list.
#[derive(Debug, Clone, Deserialize)]
pub struct Chosen {
    url: String,
    title: String,
}

/// Puts the chosen fics at the end of the list, under their own names. They are fetched one at a
/// time like any other, and with `read` they arrive as read. Returns how many joined it.
#[tauri::command]
pub async fn wanted_add(
    app: AppHandle,
    state: State<'_, AppState>,
    fics: Vec<Chosen>,
    read: bool,
) -> Result<usize, String> {
    let lib = state.lib.clone();
    let added = blocking(move || {
        let list: Vec<(String, String)> = fics.into_iter().map(|f| (f.url, f.title)).collect();
        lib.wanted_add_many(&list, read).map_err(|e| e.to_string())
    })
    .await?;
    tell(&app);
    Ok(added)
}

/// The next fic to fetch, passing over sites that rest and fics the page already has.
#[tauri::command]
pub async fn wanted_next(
    state: State<'_, AppState>,
    skip: Vec<String>,
    resting: Vec<String>,
) -> Result<Option<Wanted>, String> {
    let lib = state.lib.clone();
    blocking(move || {
        let sites: Vec<LibSite> = resting.iter().map(|s| LibSite::parse(s)).collect();
        lib.wanted_next(&sites, &skip).map_err(|e| e.to_string())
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
/// made from the PDF and `used_pdf` holds its id.
#[tauri::command]
pub async fn wanted_failed(
    app: AppHandle,
    state: State<'_, AppState>,
    key: String,
    reason: String,
    gone: bool,
) -> Result<WantedFailed, String> {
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

/// The person found a book on the other site. The copy from that link will belong to it.
#[tauri::command]
pub async fn found_elsewhere(
    state: State<'_, AppState>,
    fic_id: i64,
    url: String,
) -> Result<(), String> {
    let lib = state.lib.clone();
    blocking(move || lib.found_elsewhere(fic_id, &url).map_err(|e| e.to_string())).await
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

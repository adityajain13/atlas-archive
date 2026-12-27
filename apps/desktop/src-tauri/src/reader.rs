//! Reader commands. Each runs on a blocking thread, like the other library commands.
//! Only a change to the reading status tells the page that the library changed; spots and
//! bookmarks are saved quietly.

use crate::{blocking, changed, err, AppState};
use archive_library::{Bookmark, FontRow, FontsAdded, ReaderBook, SearchResult, Spot};
use std::path::PathBuf;
use tauri::{AppHandle, Manager, State};
#[cfg(desktop)]
use tauri_plugin_dialog::DialogExt;

#[tauri::command]
pub async fn reader_open(
    app: AppHandle,
    state: State<'_, AppState>,
    id: i64,
) -> Result<ReaderBook, String> {
    let lib = state.lib.clone();
    let opened = blocking(move || lib.reader_open(id).map_err(err)).await?;
    if opened.status_changed {
        changed(&app);
    }
    Ok(opened.book)
}

#[tauri::command]
pub async fn reader_chapter(
    state: State<'_, AppState>,
    id: i64,
    chapter: i64,
) -> Result<String, String> {
    let lib = state.lib.clone();
    blocking(move || lib.reader_chapter(id, chapter).map_err(err)).await
}

#[tauri::command]
pub async fn reader_save_spot(
    app: AppHandle,
    state: State<'_, AppState>,
    id: i64,
    spot: Spot,
    at_end: bool,
) -> Result<(), String> {
    let lib = state.lib.clone();
    let status_changed =
        blocking(move || lib.reader_save_spot(id, &spot, at_end).map_err(err)).await?;
    if status_changed {
        changed(&app);
    }
    Ok(())
}

#[tauri::command]
pub async fn reader_search(
    state: State<'_, AppState>,
    id: i64,
    query: String,
) -> Result<SearchResult, String> {
    let lib = state.lib.clone();
    blocking(move || lib.reader_search(id, &query).map_err(err)).await
}

#[tauri::command]
pub async fn bookmark_add(
    state: State<'_, AppState>,
    id: i64,
    spot: Spot,
    note: Option<String>,
) -> Result<Bookmark, String> {
    let lib = state.lib.clone();
    blocking(move || lib.bookmark_add(id, &spot, note).map_err(err)).await
}

#[tauri::command]
pub async fn bookmark_update(
    state: State<'_, AppState>,
    id: i64,
    bookmark_id: String,
    note: Option<String>,
) -> Result<(), String> {
    let lib = state.lib.clone();
    blocking(move || lib.bookmark_update(id, &bookmark_id, note).map_err(err)).await
}

#[tauri::command]
pub async fn bookmark_remove(
    state: State<'_, AppState>,
    id: i64,
    bookmark_id: String,
) -> Result<(), String> {
    let lib = state.lib.clone();
    blocking(move || lib.bookmark_remove(id, &bookmark_id).map_err(err)).await
}

#[tauri::command]
pub async fn fonts_list(state: State<'_, AppState>) -> Result<Vec<FontRow>, String> {
    let lib = state.lib.clone();
    blocking(move || lib.fonts_list().map_err(err)).await
}

/// Adds font files. On the phone they sit in the job folder of `take_incoming`, which is
/// removed once they are read, whatever the outcome.
#[tauri::command]
pub async fn fonts_add(
    app: AppHandle,
    state: State<'_, AppState>,
    paths: Vec<String>,
) -> Result<FontsAdded, String> {
    let lib = state.lib.clone();
    let root = app
        .path()
        .app_cache_dir()
        .map_err(|e| e.to_string())?
        .join("incoming");
    let paths: Vec<PathBuf> = paths.into_iter().map(PathBuf::from).collect();
    blocking(move || {
        let out = lib.fonts_add(&paths).map_err(err);
        crate::incoming::remove_job_dirs(&root, &paths);
        out
    })
    .await
}

#[tauri::command]
pub async fn fonts_remove(state: State<'_, AppState>, id: String) -> Result<(), String> {
    let lib = state.lib.clone();
    blocking(move || lib.fonts_remove(&id).map_err(err)).await
}

/// Asks for font files. None when the person cancels.
#[cfg(desktop)]
#[tauri::command]
pub async fn pick_font_paths(
    app: AppHandle,
    window: tauri::WebviewWindow,
) -> Result<Option<Vec<String>>, String> {
    blocking(move || {
        let picked = app
            .dialog()
            .file()
            .set_parent(&window)
            .add_filter("Fonts", &["ttf", "otf", "woff", "woff2"])
            .blocking_pick_files();
        Ok(picked.map(|list| list.into_iter().map(|p| p.to_string()).collect()))
    })
    .await
}

/// On the phone fonts come through the shared picker, so this answers None.
#[cfg(not(desktop))]
#[tauri::command]
pub async fn pick_font_paths() -> Result<Option<Vec<String>>, String> {
    Ok(None)
}

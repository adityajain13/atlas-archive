//! Commands for the fics of the library, one at a time.

use crate::{blocking, changed, err, AppState};
use archive_library::{FicDetail, FicPatch, FicSummary, ReadingStatus};
use std::path::PathBuf;
use tauri::{AppHandle, Manager, State};
#[cfg(desktop)]
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;

#[tauri::command]
pub async fn list_fics(state: State<'_, AppState>) -> Result<Vec<FicSummary>, String> {
    let lib = state.lib.clone();
    blocking(move || lib.list_fics().map_err(err)).await
}

#[tauri::command]
pub async fn get_fic(state: State<'_, AppState>, id: i64) -> Result<FicDetail, String> {
    let lib = state.lib.clone();
    blocking(move || lib.get_fic(id).map_err(err)).await
}

#[tauri::command]
pub async fn update_fic(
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
pub async fn set_reading_status(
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

/// Puts fics on one of the person's shelves, or takes them off it.
#[tauri::command]
pub async fn shelve(
    app: AppHandle,
    state: State<'_, AppState>,
    ids: Vec<i64>,
    shelf: String,
    on: bool,
) -> Result<(), String> {
    let lib = state.lib.clone();
    blocking(move || lib.shelve(&ids, &shelf, on).map_err(err)).await?;
    changed(&app);
    Ok(())
}

/// Gives a shelf another name, or with none takes it away. Its fics stay in the library.
#[tauri::command]
pub async fn rename_shelf(
    app: AppHandle,
    state: State<'_, AppState>,
    from: String,
    to: Option<String>,
) -> Result<(), String> {
    let lib = state.lib.clone();
    blocking(move || lib.rename_shelf(&from, to.as_deref()).map_err(err)).await?;
    changed(&app);
    Ok(())
}

#[tauri::command]
pub async fn remove_fic(app: AppHandle, state: State<'_, AppState>, id: i64) -> Result<(), String> {
    let lib = state.lib.clone();
    blocking(move || lib.remove_fic(id).map_err(err)).await?;
    changed(&app);
    Ok(())
}

/// Deletes a removed fic for good.
#[tauri::command]
pub async fn delete_fic(app: AppHandle, state: State<'_, AppState>, id: i64) -> Result<(), String> {
    let lib = state.lib.clone();
    blocking(move || lib.delete_fic(id).map_err(err)).await?;
    changed(&app);
    Ok(())
}

#[tauri::command]
pub async fn put_back_fic(
    app: AppHandle,
    state: State<'_, AppState>,
    id: i64,
) -> Result<(), String> {
    let lib = state.lib.clone();
    blocking(move || lib.put_back_fic(id).map_err(err)).await?;
    changed(&app);
    Ok(())
}

#[tauri::command]
pub async fn use_newer_copy(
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
pub async fn discard_newer_copy(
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
pub async fn export_fic(
    state: State<'_, AppState>,
    id: i64,
    dest_path: String,
) -> Result<(), String> {
    let lib = state.lib.clone();
    blocking(move || lib.export_fic(id, PathBuf::from(dest_path)).map_err(err)).await
}

#[tauri::command]
pub async fn open_fic(app: AppHandle, state: State<'_, AppState>, id: i64) -> Result<(), String> {
    let lib = state.lib.clone();
    let path = blocking(move || lib.reading_copy(id).map_err(err)).await?;
    app.opener()
        .open_path(path.to_string_lossy().into_owned(), None::<String>)
        .map_err(|e| format!("The book could not be opened: {e}"))
}

#[tauri::command]
pub async fn open_source(
    app: AppHandle,
    state: State<'_, AppState>,
    id: i64,
) -> Result<(), String> {
    let lib = state.lib.clone();
    let url = blocking(move || lib.source_url(id).map_err(err)).await?;
    let url =
        url.ok_or_else(|| "This book has no web page on AO3 or FF.net to open.".to_string())?;
    app.opener()
        .open_url(url, None::<String>)
        .map_err(|e| format!("The web page could not be opened: {e}"))
}

/// Asks where to save a clean copy. None when the person cancels.
#[cfg(desktop)]
#[tauri::command]
pub async fn pick_export_path(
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
pub async fn pick_export_path(suggested: String) -> Result<Option<String>, String> {
    let _ = suggested;
    Ok(None)
}

/// Copies a fic's reading copy into the cache, where the phone can open or share it, and returns the path.
#[tauri::command]
pub async fn make_copy(
    app: AppHandle,
    state: State<'_, AppState>,
    id: i64,
) -> Result<String, String> {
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

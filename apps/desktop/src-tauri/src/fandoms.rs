//! Commands for the fandoms.

use crate::{blocking, changed, err, AppState};
use archive_library::FandomRow;
use tauri::{AppHandle, State};

#[tauri::command]
pub async fn list_fandoms(state: State<'_, AppState>) -> Result<Vec<FandomRow>, String> {
    let lib = state.lib.clone();
    blocking(move || lib.list_fandoms().map_err(err)).await
}

#[tauri::command]
pub async fn set_fandom_colour(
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
pub async fn rename_fandom(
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
pub async fn merge_fandoms(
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
pub async fn unmerge_fandom(
    app: AppHandle,
    state: State<'_, AppState>,
    name: String,
) -> Result<Vec<FandomRow>, String> {
    let lib = state.lib.clone();
    let rows = blocking(move || lib.unmerge_fandom(&name).map_err(err)).await?;
    changed(&app);
    Ok(rows)
}

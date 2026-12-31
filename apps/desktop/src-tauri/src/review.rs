//! Commands for the review of notes, and the file of answers.

use crate::{blocking, changed, err, AppState};
use archive_library::{AnswerPick, Decision, ItemRef, PassageItem};
use std::path::PathBuf;
use tauri::{AppHandle, Manager, State};

#[tauri::command]
pub async fn list_review(
    state: State<'_, AppState>,
    fic_id: Option<i64>,
) -> Result<Vec<PassageItem>, String> {
    let lib = state.lib.clone();
    blocking(move || lib.list_review(fic_id).map_err(err)).await
}

#[tauri::command]
pub async fn list_cuts(
    state: State<'_, AppState>,
    fic_id: i64,
) -> Result<Vec<PassageItem>, String> {
    let lib = state.lib.clone();
    blocking(move || lib.list_cuts(fic_id).map_err(err)).await
}

#[tauri::command]
pub async fn answer(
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
pub async fn answer_each(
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
pub async fn accept_guesses(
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
pub async fn undo_last_answer(app: AppHandle, state: State<'_, AppState>) -> Result<bool, String> {
    let lib = state.lib.clone();
    let undone = blocking(move || lib.undo_last_answer().map_err(err)).await?;
    changed(&app);
    Ok(undone)
}

/// Writes the Review answers to a file: where the person chose, or on the phone into the cache,
/// where the save screen takes it from. Returns the path.
#[tauri::command]
pub async fn export_answers(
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

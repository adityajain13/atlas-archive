//! Commands for typo fixes and the reader's own word edits. The rules and the saving are
//! in the library (archive-library typos.rs); these run them on a blocking thread and tell
//! the page when anything was written.

use crate::{blocking, changed, AppState};
use archive_library::{EditSaved, EditSentence, FixItem, FixRef, TextSpan};
use tauri::{AppHandle, State};

#[tauri::command]
pub async fn fixes_list(
    state: State<'_, AppState>,
    fic_id: Option<i64>,
) -> Result<Vec<FixItem>, String> {
    let lib = state.lib.clone();
    blocking(move || lib.fixes_list(fic_id).map_err(|e| e.to_string())).await
}

/// Takes (`apply` true) or keeps (`apply` false) each typo fix, as one batch that undo reverts.
#[tauri::command]
pub async fn fixes_answer(
    app: AppHandle,
    state: State<'_, AppState>,
    items: Vec<FixRef>,
    apply: bool,
) -> Result<(), String> {
    let lib = state.lib.clone();
    blocking(move || lib.fixes_answer(&items, apply).map_err(|e| e.to_string())).await?;
    changed(&app);
    Ok(())
}

/// The sentence around a place in the reader, for the edit bar.
#[tauri::command]
pub async fn edit_sentence_at(
    state: State<'_, AppState>,
    fic_id: i64,
    chapter: i64,
    block: i64,
    char: i64,
) -> Result<EditSentence, String> {
    let lib = state.lib.clone();
    blocking(move || {
        lib.edit_sentence_at(fic_id, chapter, block, char)
            .map_err(|e| e.to_string())
    })
    .await
}

// The place is four plain arguments, named as the page sends them, so it is not one struct.
#[allow(clippy::too_many_arguments)]
#[tauri::command]
pub async fn edit_save(
    app: AppHandle,
    state: State<'_, AppState>,
    fic_id: i64,
    chapter: i64,
    block: i64,
    char: i64,
    sentence_old: String,
    sentence_new: String,
) -> Result<EditSaved, String> {
    let lib = state.lib.clone();
    let saved = blocking(move || {
        lib.edit_save(fic_id, chapter, block, char, sentence_old, sentence_new)
            .map_err(|e| e.to_string())
    })
    .await?;
    if saved.changed {
        changed(&app);
    }
    Ok(saved)
}

/// Changes a word or a few words everywhere in the book. Returns how many places changed.
#[tauri::command]
pub async fn edit_everywhere(
    app: AppHandle,
    state: State<'_, AppState>,
    fic_id: i64,
    old: String,
    new: String,
) -> Result<usize, String> {
    let lib = state.lib.clone();
    let places = blocking(move || {
        lib.edit_everywhere(fic_id, old, new)
            .map_err(|e| e.to_string())
    })
    .await?;
    changed(&app);
    Ok(places)
}

/// The person's own words in place of a fix. Returns the id of the edit it became.
#[tauri::command]
pub async fn fix_edit(
    app: AppHandle,
    state: State<'_, AppState>,
    fic_id: i64,
    key: String,
    line: String,
    text: String,
) -> Result<String, String> {
    let lib = state.lib.clone();
    let id = blocking(move || {
        lib.fix_edit(fic_id, &key, &line, &text)
            .map_err(|e| e.to_string())
    })
    .await?;
    changed(&app);
    Ok(id)
}

/// Deletes a text selected in the reader. Returns the id of the edit, which `edit_remove` takes
/// back.
#[tauri::command]
pub async fn edit_cut(
    app: AppHandle,
    state: State<'_, AppState>,
    fic_id: i64,
    span: TextSpan,
) -> Result<String, String> {
    let lib = state.lib.clone();
    let id = blocking(move || lib.edit_cut(fic_id, span).map_err(|e| e.to_string())).await?;
    changed(&app);
    Ok(id)
}

#[tauri::command]
pub async fn edit_remove(
    app: AppHandle,
    state: State<'_, AppState>,
    fic_id: i64,
    id: String,
) -> Result<(), String> {
    let lib = state.lib.clone();
    blocking(move || lib.edit_remove(fic_id, &id).map_err(|e| e.to_string())).await?;
    changed(&app);
    Ok(())
}

/// Whether American spelling is shown as Canadian.
#[tauri::command]
pub async fn spelling(state: State<'_, AppState>) -> Result<bool, String> {
    let lib = state.lib.clone();
    blocking(move || lib.canadian_spelling().map_err(|e| e.to_string())).await
}

/// The books are built again in the background (`start_fix_refresh`).
#[tauri::command]
pub async fn spelling_set(state: State<'_, AppState>, canadian: bool) -> Result<(), String> {
    let lib = state.lib.clone();
    blocking(move || {
        lib.set_canadian_spelling(canadian)
            .map_err(|e| e.to_string())
    })
    .await
}

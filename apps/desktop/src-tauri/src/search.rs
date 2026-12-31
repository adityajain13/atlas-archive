//! Search through every fic. What is found is sent as it is found; a new search ends the old one.

use crate::{blocking, err, AppState};
use archive_library::FoundIn;
use serde::Serialize;
use std::sync::atomic::{AtomicUsize, Ordering};
use tauri::{AppHandle, Emitter, State};

#[derive(Debug, Clone, Serialize)]
struct Found {
    run: u64,
    /// Fics looked through so far.
    done: usize,
    found: Option<FoundIn>,
}

/// Looks for `query`, sending `search-found` as it goes. Resolves when all of them are done, or
/// when a search with another number began. An empty query only ends the one that runs.
#[tauri::command]
pub async fn search_all(
    app: AppHandle,
    state: State<'_, AppState>,
    query: String,
    run: u64,
) -> Result<(), String> {
    let (lib, now) = (state.lib.clone(), state.searching.clone());
    now.store(run, Ordering::Relaxed);
    blocking(move || {
        let done = AtomicUsize::new(0);
        lib.search_all(&query, &|found| {
            if now.load(Ordering::Relaxed) != run {
                return false;
            }
            let done = done.fetch_add(1, Ordering::Relaxed) + 1;
            if found.is_some() || done.is_multiple_of(10) {
                let _ = app.emit("search-found", Found { run, done, found });
            }
            true
        })
        .map_err(err)
    })
    .await
}

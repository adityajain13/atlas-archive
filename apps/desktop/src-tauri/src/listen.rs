//! Reading aloud, on the phone only. Rust makes the words ready and keeps the voice; the phone's
//! shell downloads the voice, speaks, and answers the buttons of the car.

use crate::{blocking, err, AppState};
use archive_library::voice;
use serde::Serialize;
use std::path::PathBuf;
use tauri::{AppHandle, Manager, State};

#[derive(Debug, Clone, Serialize)]
pub struct Listen {
    /// The file with the words of the fic.
    path: String,
    /// The folder of the voice; none until it is downloaded.
    voice: Option<String>,
    url: &'static str,
    bytes: u64,
}

fn voice_dir(app: &AppHandle) -> Result<PathBuf, String> {
    let data = app.path().app_data_dir().map_err(|e| e.to_string())?;
    Ok(data.join("voice"))
}

/// Writes a fic for the voice, and says whether there is one.
#[tauri::command]
pub async fn listen_prepare(
    app: AppHandle,
    state: State<'_, AppState>,
    id: i64,
) -> Result<Listen, String> {
    let lib = state.lib.clone();
    let voice = voice_dir(&app)?;
    let dir = app
        .path()
        .app_cache_dir()
        .map_err(|e| e.to_string())?
        .join("listen");
    blocking(move || {
        let words = serde_json::to_vec(&lib.spoken(id).map_err(err)?).map_err(|e| e.to_string())?;
        // Only the fic that is listened to is kept.
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join(format!("{id}.json"));
        std::fs::create_dir_all(&dir)
            .and_then(|()| std::fs::write(&path, words))
            .map_err(|e| format!("This fic could not be made ready to listen to: {e}"))?;
        Ok(Listen {
            path: path.to_string_lossy().into_owned(),
            voice: voice::ready(&voice).then(|| voice.to_string_lossy().into_owned()),
            url: voice::URL,
            bytes: voice::BYTES,
        })
    })
    .await
}

/// Unpacks the voice that the shell downloaded, and gives its folder.
#[tauri::command]
pub async fn voice_unpack(app: AppHandle) -> Result<String, String> {
    let to = voice_dir(&app)?;
    let from = app
        .path()
        .app_cache_dir()
        .map_err(|e| e.to_string())?
        .join("voice.tar.bz2");
    blocking(move || {
        voice::unpack(&from, &to).map_err(err)?;
        Ok(to.to_string_lossy().into_owned())
    })
    .await
}

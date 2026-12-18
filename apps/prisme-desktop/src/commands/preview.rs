use super::blocking;
use crate::error::AppResult;
use crate::preview::Previews;
use crate::state::{lock, AppState};
use prisme_engine::Command;
use std::path::PathBuf;
use tauri::ipc::Response;
use tauri::{AppHandle, Manager, State};

/// Previews a track of the screen's in the headphones from its first key point, in place of
/// the one previewed; from its next one if it is the one previewed (the selected one's is an
/// action: `library.preview`).
#[tauri::command]
pub async fn play_preview(app: AppHandle, path: String) -> AppResult<()> {
    blocking(move || app.state::<Previews>().play(&app, PathBuf::from(path))).await
}

/// The preview put at `share` (0 to 1) of its track: where the screen's strip is clicked.
#[tauri::command]
pub fn seek_preview(state: State<'_, AppState>, share: f64) -> AppResult<()> {
    let preview = lock(&state.session).as_mut().and_then(|s| s.controller.status().preview);
    let Some(preview) = preview else { return Ok(()) };
    state.send(Command::SeekPreview { seconds: share.clamp(0.0, 1.0) * preview.duration_s })
}

/// The waveform of preview `id` (`dto::waveform_bytes`); empty until it is known.
#[tauri::command]
pub fn preview_waveform(previews: State<'_, Previews>, id: u64) -> Response {
    Response::new(previews.waveform(id))
}

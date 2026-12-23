//! The live sources of the software mixer: a microphone and an aux line, and talkover.

use crate::actions::mixer;
use crate::error::{AppError, AppResult};
use crate::preferences::MixerPreferences;
use crate::state::AppState;
use tauri::State;

/// How far the music ducks under the microphone (dB), one of
/// [`MixerPreferences::TALKOVER_DEPTHS`]; kept for the next start.
#[tauri::command]
pub fn set_talkover_depth(state: State<'_, AppState>, db: f32) -> AppResult<()> {
    if !MixerPreferences::TALKOVER_DEPTHS.contains(&db) {
        return Err(AppError::Other(format!("no talkover of {db} dB")));
    }
    state.update_preferences(|p| p.mixer.talkover_depth_db = db);
    mixer::send_talkover(&state)
}

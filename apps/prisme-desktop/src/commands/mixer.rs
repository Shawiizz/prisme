//! The mixer's limiter.

use crate::error::AppResult;
use crate::state::AppState;
use prisme_engine::Command;
use tauri::State;

/// Master limiter; kept for the next start.
#[tauri::command]
pub fn set_limiter(state: State<'_, AppState>, enabled: bool) -> AppResult<()> {
    state.update_preferences(|p| p.mixer.limiter = enabled);
    state.send_if_running(Command::SetLimiter { enabled })
}

//! How the mixer sounds: its limiter, what its EQ knobs do.

use crate::actions::mixer;
use crate::error::AppResult;
use crate::state::AppState;
use prisme_actions::scales::EqCut;
use prisme_engine::Command;
use tauri::State;

/// What the EQ knobs do full left; kept for the next start.
#[tauri::command]
pub fn set_eq_cut(state: State<'_, AppState>, cut: EqCut) -> AppResult<()> {
    mixer::set_eq_cut(&state, cut)
}

/// Master limiter; kept for the next start.
#[tauri::command]
pub fn set_limiter(state: State<'_, AppState>, enabled: bool) -> AppResult<()> {
    state.update_preferences(|p| p.mixer.limiter = enabled);
    state.send_if_running(Command::SetLimiter { enabled })
}

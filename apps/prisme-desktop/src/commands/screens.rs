//! The decks on a screen of their own (see `decks_window`).

use crate::decks_window;
use crate::dto::ScreenDto;
use crate::error::{AppError, AppResult};
use crate::main_window;
use crate::state::AppState;
use tauri::{AppHandle, State, WebviewWindow};

/// The screens plugged in.
#[tauri::command]
pub fn list_screens(app: AppHandle) -> Vec<ScreenDto> {
    decks_window::screens(&app)
}

/// Whether the decks' window is open.
#[tauri::command]
pub fn decks_open(app: AppHandle) -> bool {
    decks_window::is_open(&app)
}

/// The decks on the screen `screen` (its id), or in the main window alone (`None`). Not on the
/// main thread: a window opened there would wait on it.
#[tauri::command]
pub async fn set_decks_screen(
    app: AppHandle,
    state: State<'_, AppState>,
    screen: Option<String>,
) -> AppResult<()> {
    let chosen = screen.is_some();
    state.update_settings(|p| p.ui.decks_screen = screen);
    decks_window::put_away(&app, !chosen)
}

/// The decks' window of the screen chosen opened, and in front of the others if it is, or put
/// away until it is asked for again.
#[tauri::command]
pub async fn set_decks_open(app: AppHandle, open: bool) -> AppResult<()> {
    decks_window::put_away(&app, !open)?;
    if open {
        decks_window::bring_to_front(&app)?;
    }
    Ok(())
}

/// The window of the page full screen, or back as it was.
#[tauri::command]
pub fn fill_screen(window: WebviewWindow, full: bool) -> AppResult<()> {
    main_window::fill_screen(&window, full).map_err(|e| AppError::Other(e.to_string()))
}

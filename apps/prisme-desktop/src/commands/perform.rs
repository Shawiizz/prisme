//! The actions the interface asks for, as a controller's are: by their target, in the order
//! the interface sent them (it sends each once the one before reached Prisme).

use crate::actions::Actions;
use crate::commands::{replying, Outcome};
use crate::error::AppResult;
use std::path::PathBuf;
use tauri::ipc::Channel;
use tauri::{AppHandle, Manager};

/// Sends the action `target` driven to `value` as the interface asks (see
/// `Actions::perform_asked`): `reply` hears how it went.
#[tauri::command]
pub async fn perform_action(
    app: AppHandle,
    target: String,
    value: Option<f32>,
    confirmed: bool,
    track: Option<PathBuf>,
    reply: Channel<Outcome<()>>,
) {
    app.state::<Actions>().perform_asked(&app, &target, value, confirmed, track, replying(reply));
}

/// The interface's press of the key `target` lost: let go, without what its release does.
#[tauri::command]
pub async fn let_go_key(app: AppHandle, target: String) -> AppResult<()> {
    app.state::<Actions>().lose_key(&target)
}

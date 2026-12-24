//! Commands callable from the frontend (`invoke('name', args)`), by domain.

use crate::actions::Reply;
use crate::error::{AppError, AppResult};
use serde::Serialize;
use tauri::ipc::Channel;

#[cfg(any(target_os = "android", test))]
pub mod apk;
pub mod audio;
pub mod auto_dj;
pub mod controllers;
pub mod crates;
pub mod decks;
pub mod diagnostics;
pub mod edits;
pub mod export;
pub mod folders;
pub mod fx_chains;
pub mod history;
pub mod import;
pub mod library;
pub mod live;
pub mod marks;
pub mod mixer;
pub mod new_version;
pub mod pads;
pub mod perform;
pub mod preferences;
pub mod prepare;
pub mod preview;
pub mod quick_add;
pub mod recording;
pub mod rig;
#[cfg(debug_assertions)]
pub mod round_trip;
pub mod sampler;
#[cfg(desktop)]
pub mod screens;
#[cfg(debug_assertions)]
pub mod simulated;
pub mod stems;
pub mod targets;
pub mod tracks;
pub mod website;

/// Runs `work` off the commands' threads: a command that waits for the audio to restart or
/// for the disk would hold the window up meanwhile.
pub async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> AppResult<T> + Send + 'static,
) -> AppResult<T> {
    tauri::async_runtime::spawn_blocking(work).await.map_err(|e| AppError::Other(e.to_string()))?
}

/// What came of something the interface asked in its turn among the actions, told on the
/// channel it gave: what it gives, or why it failed.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub enum Outcome<R> {
    Done(R),
    Failed(AppError),
}

/// What comes of the work told on `channel`.
pub fn replying<R: Serialize + Send + 'static>(channel: Channel<Outcome<R>>) -> Reply<R> {
    Reply::to(move |outcome: AppResult<R>| {
        let outcome = match outcome {
            Ok(done) => Outcome::Done(done),
            Err(e) => Outcome::Failed(e),
        };
        // a page gone hears nothing
        let _ = channel.send(outcome);
    })
}

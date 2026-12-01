//! What the DJ marks tracks with: a colour, a rating, a genre written into their files.

use crate::actions::{browse, Actions};
use crate::commands::library::in_turn;
use crate::commands::{replying, Outcome};
use crate::error::AppError;
use crate::state::AppState;
use crate::tag_writer::TagWriter;
use prisme_actions::lane::Lane;
use std::path::PathBuf;
use tauri::ipc::Channel;
use tauri::{AppHandle, Manager};

/// Colours the tracks at `paths` (else those selected); `None` takes the colour off.
#[tauri::command]
pub async fn set_track_color(
    app: AppHandle,
    paths: Option<Vec<String>>,
    color: Option<u32>,
    reply: Channel<Outcome<()>>,
) {
    in_turn(&app, reply, move |state, db| {
        let paths = browse::tracks(state, paths);
        browse::set_color(state, db, &paths, color)
    })
}

/// Rates the track at `path` `stars` (1 to 5): the stars it has already take its rating off.
#[tauri::command]
pub async fn rate_track(app: AppHandle, path: String, stars: u8, reply: Channel<Outcome<()>>) {
    in_turn(&app, reply, move |state, db| browse::rate(state, db, &path, stars))
}

/// Writes `genre` into the tags of the files at `paths` (else of those selected; empty or `None`:
/// takes it off); the rows follow as each file is written, `reply` once all are.
#[tauri::command]
pub async fn set_track_genre(
    app: AppHandle,
    paths: Option<Vec<String>>,
    genre: Option<String>,
    reply: Channel<Outcome<()>>,
) {
    let (writer, reply) = (app.clone(), replying(reply));
    app.state::<Actions>().in_turn_on(Lane::Library, move || {
        let paths = browse::tracks(&writer.state::<AppState>(), paths);
        let genre = genre.map(|g| g.trim().to_owned()).filter(|g| !g.is_empty());
        let written =
            writer.state::<TagWriter>().set_genre(paths.into_iter().map(PathBuf::from).collect(), genre);
        // waited for off the library's lane
        tauri::async_runtime::spawn_blocking(move || {
            let failed = written.recv().unwrap_or_default();
            reply.send(if failed.is_empty() {
                Ok(())
            } else {
                Err(AppError::GenreNotWritten { files: failed })
            });
        });
    });
}

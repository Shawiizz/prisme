//! What the DJ marks tracks with: a colour, a rating, a genre.

use crate::actions::browse;
use crate::commands::library::in_turn;
use crate::commands::Outcome;
use tauri::ipc::Channel;
use tauri::AppHandle;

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

/// Gives the tracks at `paths` (else those selected) `genre` (empty or `None`: none), in the
/// library only: the files are left as they are.
#[tauri::command]
pub async fn set_track_genre(
    app: AppHandle,
    paths: Option<Vec<String>>,
    genre: Option<String>,
    reply: Channel<Outcome<()>>,
) {
    in_turn(&app, reply, move |state, db| {
        let paths = browse::tracks(state, paths);
        let genre = genre.as_deref().map(str::trim).filter(|g| !g.is_empty());
        browse::set_genre(state, db, &paths, genre)
    })
}

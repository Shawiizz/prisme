//! The prepare list: the tracks lined up for the next minutes of the set.

use crate::actions::{browse, set_list};
use crate::commands::library::in_turn;
use crate::commands::Outcome;
use crate::dto::QuickAddDto;
use crate::preferences::PinnedList;
use crate::stems_service::StemsService;
use tauri::ipc::Channel;
use tauri::{AppHandle, Manager};

/// Puts the tracks at `paths` (else those selected) at the end of the list; how many were not in
/// it. They are separated in the background if the DJ chose so: ready before the set.
#[tauri::command]
pub async fn add_to_prepare(app: AppHandle, paths: Option<Vec<String>>, reply: Channel<Outcome<usize>>) {
    let stems = app.clone();
    in_turn(&app, reply, move |state, db| {
        let paths = browse::tracks(state, paths);
        browse::add_to_prepare(state, db, Some(&stems.state::<StemsService>()), &paths)
    })
}

/// Puts the tracks at `paths` (else those selected) before the track at `before` (`None`: at the
/// end) of the list shown, the prepare list or a crate filled by hand, in their order, adding
/// those not in it.
#[tauri::command]
pub async fn place_in_list(
    app: AppHandle,
    paths: Option<Vec<String>>,
    before: Option<String>,
    reply: Channel<Outcome<()>>,
) {
    in_turn(&app, reply, move |state, db| {
        let paths = browse::tracks(state, paths);
        browse::place_in_list(state, db, &paths, before.as_deref())
    })
}

/// The tracks of the library a search for `query` finds, for the list the tracks found go to
/// (the one shown if tracks are put in it by hand, else the prepare list).
#[tauri::command]
pub async fn quick_add_search(app: AppHandle, query: String, reply: Channel<Outcome<QuickAddDto>>) {
    in_turn(&app, reply, move |state, db| set_list::search(state, db, &query))
}

/// Puts the track at `path` in that list: at its end, or after the track the cursor is on
/// (`after_cursor`).
#[tauri::command]
pub async fn quick_add(app: AppHandle, path: String, after_cursor: bool, reply: Channel<Outcome<()>>) {
    let stems = app.clone();
    in_turn(&app, reply, move |state, db| {
        set_list::put(state, db, Some(&stems.state::<StemsService>()), &path, after_cursor)
    })
}

/// Pins `list` over the list shown to build a set in, or none.
#[tauri::command]
pub async fn pin_set_list(app: AppHandle, list: Option<PinnedList>, reply: Channel<Outcome<()>>) {
    in_turn(&app, reply, move |state, db| set_list::pin(state, db, list))
}

/// Puts the tracks at `paths` (else those selected) in the list pinned before the track at
/// `before` (`None`: at its end), moving those in it already.
#[tauri::command]
pub async fn place_in_set(
    app: AppHandle,
    paths: Option<Vec<String>>,
    before: Option<String>,
    reply: Channel<Outcome<()>>,
) {
    let stems = app.clone();
    in_turn(&app, reply, move |state, db| {
        let paths = browse::tracks(state, paths);
        set_list::place(state, db, Some(&stems.state::<StemsService>()), &paths, before.as_deref())
    })
}

/// Takes the tracks at `paths` out of the list pinned.
#[tauri::command]
pub async fn remove_from_set(app: AppHandle, paths: Vec<String>, reply: Channel<Outcome<()>>) {
    in_turn(&app, reply, move |state, db| set_list::remove(state, db, &paths))
}

/// The whole library ranked against the last track of the list pinned: what follows it best
/// first.
#[tauri::command]
pub async fn library_suggest(app: AppHandle, reply: Channel<Outcome<()>>) {
    in_turn(&app, reply, move |state, _| set_list::suggest(state))
}

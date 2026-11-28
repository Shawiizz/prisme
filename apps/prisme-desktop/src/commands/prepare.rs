//! The prepare list: the tracks lined up for the next minutes of the set.

use crate::actions::Order;
use crate::actions::{browse, set_list};
use crate::commands::library::in_turn;
use crate::dto::QuickAddDto;
use crate::error::AppResult;
use crate::preferences::PinnedList;
use crate::stems_service::StemsService;
use tauri::{AppHandle, Manager};

/// Puts the tracks at `paths` (else those selected) at the end of the list; how many were not in
/// it. They are separated in the background if the DJ chose so: ready before the set.
#[tauri::command]
pub async fn add_to_prepare(app: AppHandle, paths: Option<Vec<String>>, order: Order) -> AppResult<usize> {
    let stems = app.clone();
    in_turn(app, order, move |state, db| {
        let paths = browse::tracks(state, paths);
        browse::add_to_prepare(state, db, Some(&stems.state::<StemsService>()), &paths)
    })
    .await
}

/// Puts the tracks at `paths` (else those selected) before the track at `before` (`None`: at the
/// end) of the list shown, the prepare list or a crate filled by hand, in their order, adding
/// those not in it.
#[tauri::command]
pub async fn place_in_list(
    app: AppHandle,
    paths: Option<Vec<String>>,
    before: Option<String>,
    order: Order,
) -> AppResult<()> {
    in_turn(app, order, move |state, db| {
        let paths = browse::tracks(state, paths);
        browse::place_in_list(state, db, &paths, before.as_deref())
    })
    .await
}

/// The tracks of the library a search for `query` finds, for the list the tracks found go to
/// (the one shown if tracks are put in it by hand, else the prepare list).
#[tauri::command]
pub async fn quick_add_search(app: AppHandle, query: String, order: Order) -> AppResult<QuickAddDto> {
    in_turn(app, order, move |state, db| set_list::search(state, db, &query)).await
}

/// Puts the track at `path` in that list: at its end, or after the track the cursor is on
/// (`after_cursor`).
#[tauri::command]
pub async fn quick_add(app: AppHandle, path: String, after_cursor: bool, order: Order) -> AppResult<()> {
    let stems = app.clone();
    in_turn(app, order, move |state, db| {
        set_list::put(state, db, Some(&stems.state::<StemsService>()), &path, after_cursor)
    })
    .await
}

/// Pins `list` over the list shown to build a set in, or none.
#[tauri::command]
pub async fn pin_set_list(app: AppHandle, list: Option<PinnedList>, order: Order) -> AppResult<()> {
    in_turn(app, order, move |state, db| set_list::pin(state, db, list)).await
}

/// Puts the tracks at `paths` (else those selected) in the list pinned before the track at
/// `before` (`None`: at its end), moving those in it already.
#[tauri::command]
pub async fn place_in_set(
    app: AppHandle,
    paths: Option<Vec<String>>,
    before: Option<String>,
    order: Order,
) -> AppResult<()> {
    let stems = app.clone();
    in_turn(app, order, move |state, db| {
        let paths = browse::tracks(state, paths);
        set_list::place(state, db, Some(&stems.state::<StemsService>()), &paths, before.as_deref())
    })
    .await
}

/// Takes the tracks at `paths` out of the list pinned.
#[tauri::command]
pub async fn remove_from_set(app: AppHandle, paths: Vec<String>, order: Order) -> AppResult<()> {
    in_turn(app, order, move |state, db| set_list::remove(state, db, &paths)).await
}

/// The whole library ranked against the last track of the list pinned: what follows it best
/// first.
#[tauri::command]
pub async fn library_suggest(app: AppHandle, order: Order) -> AppResult<()> {
    in_turn(app, order, move |state, _| set_list::suggest(state)).await
}

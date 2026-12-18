//! The pop-up that adds tracks to the list shown: it browses the library on its own, the list
//! shown behind it left as it is (see `actions::quick_add`). Each command tells how the pop-up
//! is after it.

use crate::actions::quick_add;
use crate::commands::library::in_turn;
use crate::commands::Outcome;
use crate::dto::{QuickAddDto, QuickAddedDto, QuickPickDto, SourceDto};
use crate::stems_service::StemsService;
use tauri::ipc::Channel;
use tauri::{AppHandle, Manager};

/// Opens the pop-up on the collection, to add to the list shown (the prepare list if tracks are
/// not put in it by hand), nothing picked.
#[tauri::command]
pub async fn quick_add_open(app: AppHandle, reply: Channel<Outcome<QuickAddDto>>) {
    in_turn(&app, reply, quick_add::open)
}

/// Shows `source` in the pop-up.
#[tauri::command]
pub async fn quick_add_show(app: AppHandle, source: SourceDto, reply: Channel<Outcome<QuickAddDto>>) {
    in_turn(&app, reply, move |state, db| quick_add::show(state, db, source.into()))
}

/// Searches the whole library for `text`; the list browsed comes back once it is empty.
#[tauri::command]
pub async fn quick_add_search(app: AppHandle, text: String, reply: Channel<Outcome<QuickAddDto>>) {
    in_turn(&app, reply, move |state, db| quick_add::search(state, db, &text))
}

/// Picks the row `at` as `how` says.
#[tauri::command]
pub async fn quick_add_pick(
    app: AppHandle,
    at: usize,
    how: QuickPickDto,
    reply: Channel<Outcome<QuickAddDto>>,
) {
    in_turn(&app, reply, move |state, db| quick_add::pick(state, db, at, how))
}

/// Picks every row shown.
#[tauri::command]
pub async fn quick_add_pick_all(app: AppHandle, reply: Channel<Outcome<QuickAddDto>>) {
    in_turn(&app, reply, quick_add::pick_all)
}

/// Lets go of every track picked.
#[tauri::command]
pub async fn quick_add_clear(app: AppHandle, reply: Channel<Outcome<QuickAddDto>>) {
    in_turn(&app, reply, quick_add::clear)
}

/// The pop-up shows `count` rows from the `first`.
#[tauri::command]
pub async fn quick_add_window(
    app: AppHandle,
    first: usize,
    count: usize,
    reply: Channel<Outcome<QuickAddDto>>,
) {
    in_turn(&app, reply, move |state, db| quick_add::window(state, db, first, count))
}

/// Puts the row `at` (else the tracks picked) at the end of the list; how many were not in it.
#[tauri::command]
pub async fn quick_add_add(app: AppHandle, at: Option<usize>, reply: Channel<Outcome<QuickAddedDto>>) {
    let stems = app.clone();
    in_turn(&app, reply, move |state, db| quick_add::add(state, db, Some(&stems.state::<StemsService>()), at))
}

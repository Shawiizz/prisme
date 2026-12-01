//! The crates: named sets of tracks, or rules for the smart ones. The side panel and the list
//! shown hear of a change with the status stream.

use crate::actions::browse;
use crate::commands::library::in_turn;
use crate::commands::Outcome;
use crate::dto::SmartRulesDto;
use prisme_library::CrateId;
use tauri::ipc::Channel;
use tauri::AppHandle;

/// A crate named `name`, shown: its id.
#[tauri::command]
pub async fn create_crate(app: AppHandle, name: String, reply: Channel<Outcome<i64>>) {
    in_turn(&app, reply, move |state, db| Ok(browse::create_crate(state, db, &name, None)?.0))
}

/// A smart crate named `name`, picking its tracks by `rules`, shown: its id.
#[tauri::command]
pub async fn create_smart_crate(
    app: AppHandle,
    name: String,
    rules: SmartRulesDto,
    reply: Channel<Outcome<i64>>,
) {
    in_turn(&app, reply, move |state, db| {
        let rules = rules.checked()?;
        Ok(browse::create_crate(state, db, &name, Some(&rules))?.0)
    })
}

/// The smart crate `id` named `name` and picking its tracks by `rules`: both at once, or neither.
#[tauri::command]
pub async fn update_smart_crate(
    app: AppHandle,
    id: i64,
    name: String,
    rules: SmartRulesDto,
    reply: Channel<Outcome<()>>,
) {
    in_turn(&app, reply, move |state, db| {
        let rules = rules.checked()?;
        browse::change_crate(state, db, CrateId(id), &name, Some(&rules))
    })
}

#[tauri::command]
pub async fn rename_crate(app: AppHandle, id: i64, name: String, reply: Channel<Outcome<()>>) {
    in_turn(&app, reply, move |state, db| browse::change_crate(state, db, CrateId(id), &name, None))
}

#[tauri::command]
pub async fn delete_crate(app: AppHandle, id: i64, reply: Channel<Outcome<()>>) {
    in_turn(&app, reply, move |state, db| browse::delete_crate(state, db, CrateId(id)))
}

/// Puts the tracks at `paths` (else those selected) in the crate `id`; how many were not in it.
#[tauri::command]
pub async fn add_to_crate(
    app: AppHandle,
    id: i64,
    paths: Option<Vec<String>>,
    reply: Channel<Outcome<usize>>,
) {
    in_turn(&app, reply, move |state, db| {
        let paths = browse::tracks(state, paths);
        browse::add_to_crate(state, db, CrateId(id), &paths)
    })
}

//! The chains of effects saved: kept from a deck's or the unit's, put back on one, forgotten.

use crate::actions::fx;
use crate::error::AppResult;
use crate::state::AppState;
use prisme_engine::Chain;
use tauri::State;

/// The chain of `deck`, or the unit's (none).
fn chain(deck: Option<usize>) -> Chain {
    deck.map_or(Chain::Unit, Chain::Deck)
}

/// The effects of the chain of `deck` (none: the unit's) kept as `name`, over the chain of that
/// name if one is; returns its id.
#[tauri::command]
pub fn save_fx_chain(state: State<'_, AppState>, deck: Option<usize>, name: String) -> AppResult<u32> {
    fx::save_fx_chain(&state, chain(deck), &name)
}

/// The saved chain `id` put on the chain of `deck` (none: the unit's).
#[tauri::command]
pub fn load_fx_chain(state: State<'_, AppState>, deck: Option<usize>, id: u32) -> AppResult<()> {
    fx::load_fx_chain(&state, chain(deck), id)
}

#[tauri::command]
pub fn delete_fx_chain(state: State<'_, AppState>, id: u32) -> AppResult<()> {
    fx::delete_fx_chain(&state, id)
}

//! What the DJ did to the lists tracks are put in by hand, the prepare list and the crates
//! filled by hand, undone and done again (Ctrl + Z, Ctrl + Shift + Z): each change keeps the
//! list as it was before it and after it.

use super::browse;
use crate::error::AppResult;
use crate::state::{lock, AppState};
use prisme_library::{CrateId, LibraryDb};
use std::path::Path;

/// A list tracks are put in by hand, in an order of its own.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum HandList {
    #[default]
    Prepare,
    Crate(CrateId),
}

/// The tracks of `list`, in its order.
pub fn paths(db: &LibraryDb, list: HandList) -> AppResult<Vec<String>> {
    let entries = match list {
        HandList::Prepare => db.prepare_list()?,
        HandList::Crate(id) => db.crate_tracks(id)?,
    };
    Ok(entries.into_iter().map(|e| e.path).collect())
}

/// The most changes kept to undo.
const KEPT: usize = 100;

/// A change to a list: its tracks in their order before it and after it.
#[derive(Debug, Clone)]
struct ListEdit {
    list: HandList,
    before: Vec<String>,
    after: Vec<String>,
}

/// The changes done, the last last, and those undone, to do again.
#[derive(Debug, Default)]
pub struct ListEdits {
    done: Vec<ListEdit>,
    undone: Vec<ListEdit>,
}

/// Does `change` to `list`, kept to be undone if it changed what the list holds or its order.
pub fn changing<T>(
    state: &AppState,
    db: &LibraryDb,
    list: HandList,
    change: impl FnOnce() -> AppResult<T>,
) -> AppResult<T> {
    let before = paths(db, list)?;
    let done = change()?;
    let after = paths(db, list)?;
    if before != after {
        let mut library = lock(&state.library);
        let edits = &mut library.edits;
        edits.done.push(ListEdit { list, before, after });
        if edits.done.len() > KEPT {
            edits.done.remove(0);
        }
        edits.undone.clear();
    }
    Ok(done)
}

/// The last change to a list undone; nothing without one.
pub fn undo(state: &AppState, db: &LibraryDb) -> AppResult<()> {
    let Some(edit) = lock(&state.library).edits.done.pop() else { return Ok(()) };
    put(state, db, edit.list, &edit.before)?;
    lock(&state.library).edits.undone.push(edit);
    Ok(())
}

/// The last change undone done again; nothing without one.
pub fn redo(state: &AppState, db: &LibraryDb) -> AppResult<()> {
    let Some(edit) = lock(&state.library).edits.undone.pop() else { return Ok(()) };
    put(state, db, edit.list, &edit.after)?;
    lock(&state.library).edits.done.push(edit);
    Ok(())
}

/// `list` made to hold `paths`, in their order: the others taken out of it.
fn put(state: &AppState, db: &LibraryDb, list: HandList, wanted: &[String]) -> AppResult<()> {
    let now = paths(db, list)?;
    let gone: Vec<&Path> = now.iter().filter(|p| !wanted.contains(p)).map(Path::new).collect();
    let kept: Vec<&Path> = wanted.iter().map(Path::new).collect();
    match list {
        HandList::Prepare => {
            db.remove_from_prepare(&gone)?;
            // in their order, at the end one after the other
            db.place_in_prepare(&kept, None)?;
            browse::prepare_changed(state, db);
        }
        HandList::Crate(id) => {
            db.remove_from_crate(id, &gone)?;
            db.place_in_crate(id, &kept, None)?;
            browse::crates_changed(state, db, Some(id))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::bench::Bench;

    fn prepared(bench: &Bench) -> Vec<String> {
        paths(&bench.library, HandList::Prepare).unwrap()
    }

    #[test]
    fn the_changes_to_a_list_are_undone_and_done_again_in_turn() {
        let bench = Bench::new();
        let (state, db) = (&bench.state, &*bench.library);
        let paths = |names: &[&str]| names.iter().map(|n| format!("C:/Music/{n}.mp3")).collect::<Vec<_>>();
        browse::add_to_prepare(state, db, None, &paths(&["a", "b"])).unwrap();
        browse::place_in_prepare(state, db, &paths(&["b"]), Some("C:/Music/a.mp3")).unwrap();
        browse::add_to_prepare(state, db, None, &paths(&["b"])).unwrap();
        assert_eq!(prepared(&bench), paths(&["b", "a"]), "added again: nothing to undo");

        undo(state, db).unwrap();
        assert_eq!(prepared(&bench), paths(&["a", "b"]), "the order as it was");
        undo(state, db).unwrap();
        assert!(prepared(&bench).is_empty(), "the tracks added taken out");
        undo(state, db).unwrap();
        redo(state, db).unwrap();
        redo(state, db).unwrap();
        assert_eq!(prepared(&bench), paths(&["b", "a"]));

        undo(state, db).unwrap();
        browse::add_to_prepare(state, db, None, &paths(&["c"])).unwrap();
        redo(state, db).unwrap();
        assert_eq!(prepared(&bench), paths(&["a", "b", "c"]), "a change made: nothing undone to redo");
    }
}

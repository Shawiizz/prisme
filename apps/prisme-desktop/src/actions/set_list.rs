//! The list a set is built in, the prepare list or a crate filled by hand: the tracks found by
//! a search go there ([`search`], [`put`]), each told how it would follow the last of it.

use super::browse;
use crate::dto::{FoundTrackDto, LinkDto, NamedTrackDto, QuickAddDto, SetListDto};
use crate::error::AppResult;
use crate::state::{lock, AppState};
use crate::stems_service::StemsService;
use prisme_library::browse::List;
use prisme_library::mix::Link;
use prisme_library::{CrateId, LibraryDb};

/// The most tracks a search for the list shows.
const FOUND: usize = 30;

/// A list tracks are put in by hand, in an order of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SetList {
    Prepare,
    Crate(CrateId),
}

/// The list the tracks found go to: the one shown if tracks are put in it by hand, else the
/// prepare list.
pub fn target(state: &AppState, db: &LibraryDb) -> AppResult<SetList> {
    let source = state.browse(|l| l.browser.source().clone());
    Ok(match source {
        List::Crate(id) if db.crate_rules(id)?.is_none() => SetList::Crate(id),
        _ => SetList::Prepare,
    })
}

/// The tracks of `list`, in its order.
fn paths(db: &LibraryDb, list: SetList) -> AppResult<Vec<String>> {
    let entries = match list {
        SetList::Prepare => db.prepare_list()?,
        SetList::Crate(id) => db.crate_tracks(id)?,
    };
    Ok(entries.into_iter().map(|e| e.path).collect())
}

/// The tracks of the library a search for `query` finds, for the list they would go to: where
/// those already in it are, and how each would follow its last track.
pub fn search(state: &AppState, db: &LibraryDb, query: &str) -> AppResult<QuickAddDto> {
    let list = target(state, db)?;
    let paths = paths(db, list)?;
    let library = lock(&state.library);
    let browser = &library.browser;
    let catalogue = browser.catalogue();
    let last = paths.last().and_then(|path| catalogue.find(path)).map(|id| catalogue.get(id));
    let found = if query.trim().is_empty() { Vec::new() } else { browser.search(query, FOUND) };
    let found = found
        .into_iter()
        .map(|track| FoundTrackDto {
            place: paths.iter().position(|path| *path == track.path).map(|at| at + 1),
            link: last
                .filter(|last| last.path != track.path)
                .map(|last| LinkDto::of(&Link::between(last, track))),
            track: NamedTrackDto::of(track),
        })
        .collect();
    let list = match list {
        SetList::Prepare => SetListDto::Prepare,
        SetList::Crate(id) => {
            let name =
                browser.crates().iter().find(|c| c.id == id).map(|c| c.name.clone()).unwrap_or_default();
            SetListDto::Crate { id: id.0, name }
        }
    };
    Ok(QuickAddDto { list, after: last.map(NamedTrackDto::of), found })
}

/// Puts the track at `path` in the list the tracks found go to: at its end, or right after the
/// track the cursor is on when that list is shown (`after_cursor`). In the prepare list, it is
/// separated in the background if the DJ chose so.
pub fn put(
    state: &AppState,
    db: &LibraryDb,
    stems: Option<&StemsService>,
    path: &str,
    after_cursor: bool,
) -> AppResult<()> {
    let list = target(state, db)?;
    let one = [path.to_owned()];
    let in_list = paths(db, list)?;
    let cursor =
        after_cursor.then(|| lock(&state.library).browser.cursor().map(|t| t.path.clone())).flatten();
    match (cursor.and_then(|cursor| in_list.iter().position(|p| *p == cursor)), list) {
        (Some(at), _) => browse::place_in_list(state, db, &one, in_list.get(at + 1).map(String::as_str))?,
        (None, SetList::Crate(id)) => drop(browse::add_to_crate(state, db, id, &one)?),
        (None, SetList::Prepare) => {}
    }
    // at its end if it is not in it yet, and its stems made in the background
    if list == SetList::Prepare {
        browse::add_to_prepare(state, db, stems, &one)?;
    }
    Ok(())
}

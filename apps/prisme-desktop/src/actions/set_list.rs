//! The list a set is built in, the prepare list or a crate filled by hand. Pinned over the list
//! shown ([`pin`]), it takes the tracks dragged into it at their place ([`place`]); the tracks
//! found by a search go there too ([`search`], [`put`]), each told how it would follow the
//! last of it, as each track of the list is told how it follows the one before it.

use super::browse;
use super::list_edits::changing;
use crate::dto::{FoundTrackDto, LinkDto, NamedTrackDto, QuickAddDto, SetListDto, SetPaneDto, SetRowDto};
use crate::error::{AppError, AppResult};
use crate::preferences::PinnedList;
use crate::state::{lock, AppState};
use crate::stems_service::StemsService;
use prisme_library::browse::{Browser, Column, List, Scope};
use prisme_library::catalogue::Track;
use prisme_library::mix::{Link, MixReference};
use prisme_library::{CrateId, LibraryDb};
use std::path::Path;
use tracing::error;

/// The most tracks a search for the list shows.
const FOUND: usize = 30;

/// A list tracks are put in by hand, in an order of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SetList {
    Prepare,
    Crate(CrateId),
}

impl SetList {
    fn of(pinned: PinnedList) -> Self {
        match pinned {
            PinnedList::Prepare => Self::Prepare,
            PinnedList::Crate { id } => Self::Crate(CrateId(id)),
        }
    }

    fn dto(self, browser: &Browser) -> SetListDto {
        match self {
            Self::Prepare => SetListDto::Prepare,
            Self::Crate(id) => {
                let name = browser.crates().iter().find(|c| c.id == id).map(|c| c.name.clone());
                SetListDto::Crate { id: id.0, name: name.unwrap_or_default() }
            }
        }
    }
}

/// The list pinned over the list shown, and its tracks in their order.
#[derive(Debug, Clone)]
pub struct PinnedSet {
    pub list: SetList,
    pub paths: Vec<String>,
}

impl PinnedSet {
    /// The place of the track at `path` in it, from 1.
    pub fn place(&self, path: &str) -> Option<usize> {
        self.paths.iter().position(|p| p == path).map(|at| at + 1)
    }

    /// As its pane shows it: each track told how it follows the one before it.
    pub fn pane(&self, browser: &Browser) -> SetPaneDto {
        let catalogue = browser.catalogue();
        let tracks: Vec<Option<&Track>> =
            self.paths.iter().map(|path| catalogue.find(path).map(|id| catalogue.get(id))).collect();
        let rows = self
            .paths
            .iter()
            .zip(&tracks)
            .enumerate()
            .map(|(at, (path, track))| {
                let before = at.checked_sub(1).and_then(|before| tracks[before]);
                SetRowDto {
                    track: track.map_or_else(|| unknown(path), NamedTrackDto::of),
                    duration_s: track.and_then(|t| t.record.as_ref()).and_then(|r| r.duration_s),
                    link: before
                        .zip(*track)
                        .map(|(before, track)| LinkDto::of(&Link::between(before, track))),
                }
            })
            .collect();
        let bpm = |track: Option<&Option<&Track>>| track.copied().flatten().and_then(|t| t.bpm);
        SetPaneDto {
            list: self.list.dto(browser),
            duration_s: tracks
                .iter()
                .filter_map(|t| t.and_then(|t| t.record.as_ref()).and_then(|r| r.duration_s))
                .sum(),
            first_bpm: bpm(tracks.first()),
            last_bpm: bpm(tracks.last()),
            rows,
        }
    }
}

/// A track the library does not know, by its file's name.
fn unknown(path: &str) -> NamedTrackDto {
    let title =
        Path::new(path).file_stem().map_or_else(|| path.to_owned(), |s| s.to_string_lossy().into_owned());
    NamedTrackDto { path: path.to_owned(), title, artist: None, bpm: None, key: None }
}

/// The list pinned read again from the database as the preferences name it: one gone (a crate
/// deleted) is unpinned.
pub fn refresh(state: &AppState, db: &LibraryDb) {
    let pinned = state.preferences.read(|p| p.library.pinned).map(SetList::of);
    let set = pinned.and_then(|list| {
        if let SetList::Crate(id) = list {
            if !lock(&state.library).browser.crates().iter().any(|c| c.id == id && c.rules.is_none()) {
                state.update_preferences(|p| p.library.pinned = None);
                return None;
            }
        }
        match paths(db, list) {
            Ok(paths) => Some(PinnedSet { list, paths }),
            Err(e) => {
                error!("the list pinned not read: {e}");
                None
            }
        }
    });
    let range = state.preferences.read(|p| p.dj.pitch_range);
    state.browse(|l| {
        l.browser.set_in_set(set.iter().flat_map(|set| set.paths.iter().map(String::as_str)));
        // suggesting what follows the set: what follows its end now
        let end = set.as_ref().and_then(|set| set.paths.last().cloned());
        let ranked = l.browser.scope() == Scope::Library && l.browser.sort().column == Column::Mix;
        l.suggesting = l.suggesting.take().filter(|_| ranked).and(end);
        if let Some(end) = l.suggesting.clone() {
            let mix = reference(&l.browser, &end, range);
            l.browser.set_mix(mix);
        }
        l.set = set;
    });
    state.set_changed();
}

/// The track at `path` as the tracks that would follow it are ranked against: its tempo and
/// key, the tempo fader reaching `range`, the keys held as their tempos change (as a set is
/// prepared, and as the links between its tracks tell).
fn reference(browser: &Browser, path: &str, range: f64) -> MixReference {
    let catalogue = browser.catalogue();
    let track = catalogue.find(path).map(|id| catalogue.get(id));
    MixReference {
        bpm: track.and_then(|t| t.bpm),
        key: track.and_then(|t| t.key),
        path: Some(path.to_owned()),
        range,
        key_lock: true,
    }
}

/// The whole library ranked against the last track of the list pinned, what follows it best
/// first, those in the list last: ranked again as the list's end changes, until the rows are
/// sorted or scoped otherwise.
pub fn suggest(state: &AppState) -> AppResult<()> {
    let end = {
        let library = lock(&state.library);
        let set = library.set.as_ref().ok_or(AppError::NoListPinned)?;
        set.paths.last().cloned().ok_or(AppError::EmptySet)?
    };
    let range = state.preferences.read(|p| p.dj.pitch_range);
    state.browse(|l| {
        let mix = reference(&l.browser, &end, range);
        l.suggesting = Some(end);
        l.browser.set_scope(Scope::Library);
        l.browser.set_mix(mix);
        let sort = l.browser.sort();
        // sorted by how well they follow, the best first: a sort by it the other way turns
        if sort.column != Column::Mix || sort.descending {
            l.browser.sort_by(Column::Mix, None);
        }
    });
    Ok(())
}

/// Pins `list` over the list shown, or none; a smart crate, its tracks picked by its rules, is
/// not one to put tracks in.
pub fn pin(state: &AppState, db: &LibraryDb, list: Option<PinnedList>) -> AppResult<()> {
    if let Some(PinnedList::Crate { id }) = list {
        if db.crate_rules(CrateId(id))?.is_some() {
            return Err(AppError::SmartCrate);
        }
    }
    state.update_preferences(|p| p.library.pinned = list);
    refresh(state, db);
    Ok(())
}

/// The list the tracks found go to: the one pinned, else the one shown if tracks are put in it
/// by hand, else the prepare list.
pub fn target(state: &AppState, db: &LibraryDb) -> AppResult<SetList> {
    if let Some(set) = lock(&state.library).set.as_ref() {
        return Ok(set.list);
    }
    let source = state.browse(|l| l.browser.source().clone());
    Ok(match source {
        List::Crate(id) if db.crate_rules(id)?.is_none() => SetList::Crate(id),
        _ => SetList::Prepare,
    })
}

/// The tracks of `list`, in its order.
pub(super) fn paths(db: &LibraryDb, list: SetList) -> AppResult<Vec<String>> {
    let entries = match list {
        SetList::Prepare => db.prepare_list()?,
        SetList::Crate(id) => db.crate_tracks(id)?,
    };
    Ok(entries.into_iter().map(|e| e.path).collect())
}

/// Puts `paths` in `list` before the track at `before` (`None`: at its end), moving those in it
/// already; in the prepare list, they are separated in the background if the DJ chose so.
fn put_in(
    state: &AppState,
    db: &LibraryDb,
    stems: Option<&StemsService>,
    list: SetList,
    paths: &[String],
    before: Option<&str>,
) -> AppResult<()> {
    let paths_of: Vec<&Path> = paths.iter().map(Path::new).collect();
    match list {
        SetList::Prepare => {
            changing(state, db, list, || Ok(db.place_in_prepare(&paths_of, before.map(Path::new))?))?;
            // in it now: only their stems made in the background
            browse::add_to_prepare(state, db, stems, paths)?;
        }
        SetList::Crate(id) => {
            changing(state, db, list, || Ok(db.place_in_crate(id, &paths_of, before.map(Path::new))?))?;
            browse::crates_changed(state, db, Some(id))?;
        }
    }
    Ok(())
}

/// Puts `paths` in the list pinned before the track at `before` (`None`: at its end), moving
/// those in it already.
pub fn place(
    state: &AppState,
    db: &LibraryDb,
    stems: Option<&StemsService>,
    paths: &[String],
    before: Option<&str>,
) -> AppResult<()> {
    let list = lock(&state.library).set.as_ref().map(|set| set.list).ok_or(AppError::NoListPinned)?;
    put_in(state, db, stems, list, paths, before)
}

/// Takes `paths` out of the list pinned, their files left as they are.
pub fn remove(state: &AppState, db: &LibraryDb, paths: &[String]) -> AppResult<()> {
    let list = lock(&state.library).set.as_ref().map(|set| set.list).ok_or(AppError::NoListPinned)?;
    let paths_of: Vec<&Path> = paths.iter().map(Path::new).collect();
    match list {
        SetList::Prepare => {
            changing(state, db, list, || Ok(db.remove_from_prepare(&paths_of)?))?;
            browse::prepare_changed(state, db);
        }
        SetList::Crate(id) => {
            changing(state, db, list, || Ok(db.remove_from_crate(id, &paths_of)?))?;
            browse::crates_changed(state, db, Some(id))?;
        }
    }
    Ok(())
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
    Ok(QuickAddDto { list: list.dto(browser), after: last.map(NamedTrackDto::of), found })
}

/// Puts the track at `path` in the list the tracks found go to: at its end, or right after the
/// track the cursor is on when it is in that list (`after_cursor`).
pub fn put(
    state: &AppState,
    db: &LibraryDb,
    stems: Option<&StemsService>,
    path: &str,
    after_cursor: bool,
) -> AppResult<()> {
    let list = target(state, db)?;
    let in_list = paths(db, list)?;
    if !after_cursor && in_list.iter().any(|p| p == path) {
        return Ok(());
    }
    let cursor =
        after_cursor.then(|| lock(&state.library).browser.cursor().map(|t| t.path.clone())).flatten();
    let at = cursor.and_then(|cursor| in_list.iter().position(|p| *p == cursor));
    let before = at.and_then(|at| in_list.get(at + 1)).map(String::as_str);
    put_in(state, db, stems, list, &[path.to_owned()], before)
}

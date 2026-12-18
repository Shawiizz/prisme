//! Adding tracks to the list shown, the prepare list or a crate filled by hand, from a pop-up
//! that browses the library on its own: the list it shows, its search and the tracks picked are
//! its own, the list shown behind it is left as it is. The tracks picked stay picked from one
//! list to the next, and go to the end of the list when the DJ says so.

use super::browse::{self, Around, Library};
use super::list_edits::{paths, HandList};
use crate::dto::{QuickAddDto, QuickAddRowDto, QuickAddTargetDto, QuickAddedDto, QuickPickDto, SourceDto};
use crate::error::AppResult;
use crate::state::{lock, AppState};
use crate::stems_service::StemsService;
use prisme_library::browse::{Browser, List};
use prisme_library::catalogue::TrackId;
use prisme_library::LibraryDb;
use std::collections::HashSet;

/// How many rows the window shows until the interface asks for another.
const WINDOW: usize = 30;

/// The pop-up's own browsing.
#[derive(Debug, Default)]
pub struct QuickAdd {
    target: HandList,
    source: List,
    search: String,
    /// The tracks of the whole library, by their titles: what a search looks in.
    whole: Vec<TrackId>,
    /// The tracks of the list browsed.
    listed: Vec<TrackId>,
    /// Those the search finds in the library, else the same as `listed`.
    shown: Vec<TrackId>,
    /// The tracks picked, in the order they were picked.
    picked: Vec<TrackId>,
    /// The row a range picked from starts on.
    anchor: Option<usize>,
    /// The tracks of the list they go to, as it holds them now.
    held: HashSet<String>,
    window: (usize, usize),
    /// Moved each time another list is shown or the search changes.
    moves: u64,
}

impl QuickAdd {
    fn hold(&mut self, browser: &Browser, held: Vec<String>) {
        self.held = held.into_iter().collect();
        let held = |id: &TrackId| self.held.contains(&browser.catalogue().get(*id).path);
        let picked = std::mem::take(&mut self.picked);
        self.picked = picked.into_iter().filter(|id| !held(id)).collect();
    }

    fn is_held(&self, browser: &Browser, id: TrackId) -> bool {
        self.held.contains(&browser.catalogue().get(id).path)
    }

    /// Shows `source`, whose tracks are `listed`, nothing searched.
    fn show(&mut self, source: List, listed: Vec<TrackId>) {
        self.source = source;
        self.listed = listed;
        self.search.clear();
        self.shown = self.listed.clone();
        self.anchor = None;
        self.moves += 1;
    }

    /// Searches the whole library for `text`; the list browsed again once nothing is typed.
    fn search(&mut self, browser: &Browser, text: &str) {
        self.search = text.to_owned();
        self.shown =
            if text.trim().is_empty() { self.listed.clone() } else { browser.narrow(&self.whole, text) };
        self.anchor = None;
        self.moves += 1;
    }

    /// The row `at` picked as `how` says, if it is not in the list already.
    fn pick(&mut self, browser: &Browser, at: usize, how: QuickPickDto) {
        let Some(&id) = self.shown.get(at) else { return };
        let from = match how {
            QuickPickDto::Range => self.anchor.filter(|&anchor| anchor < self.shown.len()),
            QuickPickDto::Toggle => None,
        };
        match from {
            Some(from) => {
                let range = self.shown[from.min(at)..=from.max(at)].to_vec();
                for id in range {
                    self.join(browser, id);
                }
            }
            None => match self.picked.iter().position(|&picked| picked == id) {
                Some(place) => {
                    self.picked.remove(place);
                }
                None => self.join(browser, id),
            },
        }
        if how == QuickPickDto::Toggle || from.is_none() {
            self.anchor = Some(at);
        }
    }

    /// Every row shown picked, but those in the list already.
    fn pick_all(&mut self, browser: &Browser) {
        for id in self.shown.clone() {
            self.join(browser, id);
        }
    }

    fn join(&mut self, browser: &Browser, id: TrackId) {
        if !self.is_held(browser, id) && !self.picked.contains(&id) {
            self.picked.push(id);
        }
    }

    /// The tracks an add puts in the list: the row `at`, else the tracks picked; their paths.
    fn to_add(&self, browser: &Browser, at: Option<usize>) -> Vec<TrackId> {
        match at {
            Some(at) => {
                self.shown.get(at).copied().filter(|&id| !self.is_held(browser, id)).into_iter().collect()
            }
            None => self.picked.clone(),
        }
    }

    fn view(&self, browser: &Browser, around: &Around) -> QuickAddDto {
        let catalogue = browser.catalogue();
        let first = self.window.0.min(self.shown.len().saturating_sub(self.window.1));
        let last = (first + self.window.1).min(self.shown.len());
        let rows = self.shown[first..last].iter().map(|&id| {
            let track = catalogue.get(id);
            let record = track.record.as_ref();
            let (fits, pitch) = around.compared(track);
            QuickAddRowDto {
                path: track.path.clone(),
                title: track.title.clone(),
                artist: record.and_then(|r| r.tags.artist.clone()),
                bpm: track.bpm,
                key: track.key.map(Into::into),
                duration_s: record.and_then(|r| r.duration_s).unwrap_or(0.0),
                selected: self.picked.contains(&id),
                added: self.held.contains(&track.path),
                fits,
                pitch: pitch.map(|p| p.percent),
                reachable: pitch.is_some_and(|p| p.reachable),
            }
        });
        QuickAddDto {
            target: match self.target {
                HandList::Prepare => QuickAddTargetDto::Prepare,
                HandList::Crate(id) => {
                    let name = browser.crates().iter().find(|c| c.id == id).map(|c| c.name.clone());
                    QuickAddTargetDto::Crate { id: id.0, name: name.unwrap_or_default() }
                }
            },
            source: SourceDto::from(&self.source),
            search: self.search.clone(),
            count: self.shown.len(),
            picked: self.picked.len(),
            listed: self.moves,
            first,
            rows: rows.collect(),
        }
    }
}

/// The list the pop-up adds to when it opens: the list shown if tracks are put in it by hand,
/// else the prepare list.
fn target(browser: &Browser) -> HandList {
    match browser.source() {
        List::Crate(id) if browser.crate_rules(*id).is_none() => HandList::Crate(*id),
        _ => HandList::Prepare,
    }
}

/// The tracks of `source` the library knows, each once: in the list's own order if it has one,
/// else by their titles.
fn listed(state: &AppState, db: &LibraryDb, source: &List) -> AppResult<Vec<TrackId>> {
    let mut tracks = match source {
        List::Collection => lock(&state.library).browser.collection(),
        _ => {
            let read = browse::read(state, db, source)?;
            let entries = lock(&state.library).browser.entries(read.rows);
            entries.into_iter().map(|entry| entry.track).collect()
        }
    };
    let mut library = lock(&state.library);
    let browser = &mut library.browser;
    let mut seen = HashSet::new();
    tracks.retain(|&id| browser.catalogue().get(id).analysed() && seen.insert(id));
    if !browser.keeps_order(source) {
        browser.sort_by_title(&mut tracks);
    }
    Ok(tracks)
}

/// Does `change` to the pop-up, the list the tracks go to read again first; how it is then.
fn turn(
    state: &AppState,
    db: &LibraryDb,
    change: impl FnOnce(&mut QuickAdd, &Browser),
) -> AppResult<QuickAddDto> {
    let target = lock(&state.library).quick_add.target;
    let held = paths(db, target)?;
    let mut library = lock(&state.library);
    let Library { browser, quick_add, around, .. } = &mut *library;
    quick_add.hold(browser, held);
    change(quick_add, browser);
    Ok(quick_add.view(browser, around))
}

/// Opens the pop-up on the collection, nothing picked, to add to the list shown.
pub fn open(state: &AppState, db: &LibraryDb) -> AppResult<QuickAddDto> {
    let target = target(&lock(&state.library).browser);
    let whole = listed(state, db, &List::Collection)?;
    lock(&state.library).quick_add = QuickAdd {
        target,
        source: List::Collection,
        shown: whole.clone(),
        listed: whole.clone(),
        whole,
        window: (0, WINDOW),
        ..QuickAdd::default()
    };
    turn(state, db, |_, _| {})
}

/// Shows `source` in the pop-up.
pub fn show(state: &AppState, db: &LibraryDb, source: List) -> AppResult<QuickAddDto> {
    let tracks = listed(state, db, &source)?;
    turn(state, db, |quick_add, _| quick_add.show(source, tracks))
}

/// Searches the whole library for `text`.
pub fn search(state: &AppState, db: &LibraryDb, text: &str) -> AppResult<QuickAddDto> {
    turn(state, db, |quick_add, browser| quick_add.search(browser, text))
}

/// Picks the row `at` as `how` says.
pub fn pick(state: &AppState, db: &LibraryDb, at: usize, how: QuickPickDto) -> AppResult<QuickAddDto> {
    turn(state, db, |quick_add, browser| quick_add.pick(browser, at, how))
}

/// Picks every row shown.
pub fn pick_all(state: &AppState, db: &LibraryDb) -> AppResult<QuickAddDto> {
    turn(state, db, |quick_add, browser| quick_add.pick_all(browser))
}

/// Lets go of every track picked.
pub fn clear(state: &AppState, db: &LibraryDb) -> AppResult<QuickAddDto> {
    turn(state, db, |quick_add, _| quick_add.picked.clear())
}

/// The pop-up shows `count` rows from the `first`.
pub fn window(state: &AppState, db: &LibraryDb, first: usize, count: usize) -> AppResult<QuickAddDto> {
    turn(state, db, |quick_add, _| quick_add.window = (first, count))
}

/// Puts the row `at` (else the tracks picked) at the end of the list, those in it left out;
/// they are separated in the background if the DJ chose so, a track of the prepare list.
pub fn add(
    state: &AppState,
    db: &LibraryDb,
    stems: Option<&StemsService>,
    at: Option<usize>,
) -> AppResult<QuickAddedDto> {
    let (target, adding) = {
        let mut library = lock(&state.library);
        let Library { browser, quick_add, .. } = &mut *library;
        let held = paths(db, quick_add.target)?;
        quick_add.hold(browser, held);
        let adding: Vec<String> = quick_add
            .to_add(browser, at)
            .into_iter()
            .map(|id| browser.catalogue().get(id).path.clone())
            .collect();
        (quick_add.target, adding)
    };
    let added = match target {
        HandList::Prepare => browse::add_to_prepare(state, db, stems, &adding)?,
        HandList::Crate(id) => browse::add_to_crate(state, db, id, &adding)?,
    };
    Ok(QuickAddedDto { added, quick_add: turn(state, db, |_, _| {})? })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::bench::Bench;
    use prisme_library::{FileStamp, TrackRecord};
    use prisme_media::TrackTags;
    use std::path::{Path, PathBuf};

    const TITLES: [&str; 4] = ["Alpha", "Bravo", "Charlie", "Delta"];

    fn path(title: &str) -> String {
        format!("C:/Music/{}.mp3", title.to_lowercase())
    }

    /// A bench whose library holds the tracks of `TITLES` in `C:/Music`.
    fn library() -> Bench {
        let bench = Bench::new();
        for title in TITLES {
            let tags = TrackTags { title: Some(title.into()), ..TrackTags::default() };
            let record = TrackRecord::analyzed(
                Path::new(&path(title)),
                FileStamp { size: 1, modified_ms: 1 },
                60.0,
                Default::default(),
                tags,
            );
            bench.library.save(&record).unwrap();
        }
        browse::start(&bench.state, &bench.library, vec![PathBuf::from("C:/Music")]);
        bench
    }

    fn titles(view: &QuickAddDto) -> Vec<&str> {
        view.rows.iter().map(|row| row.title.as_str()).collect()
    }

    fn picked(view: &QuickAddDto) -> Vec<&str> {
        view.rows.iter().filter(|row| row.selected).map(|row| row.title.as_str()).collect()
    }

    #[test]
    fn it_opens_on_the_collection_to_add_to_the_prepare_list_or_the_crate_shown() {
        let bench = library();
        let (state, db) = (&bench.state, &*bench.library);
        let view = open(state, db).unwrap();
        assert_eq!(titles(&view), TITLES);
        assert_eq!(view.target, QuickAddTargetDto::Prepare);
        assert_eq!(view.source, SourceDto::Collection);

        let id = db.create_crate("Warm-up").unwrap();
        browse::crates_changed(state, db, None).unwrap();
        browse::open(state, db, List::Crate(id)).unwrap();
        let view = open(state, db).unwrap();
        assert_eq!(view.target, QuickAddTargetDto::Crate { id: id.0, name: "Warm-up".into() });
        assert_eq!(*lock(&state.library).browser.source(), List::Crate(id), "the list shown stays");
    }

    #[test]
    fn a_search_looks_in_the_whole_library_and_the_list_comes_back_once_it_is_emptied() {
        let bench = library();
        let (state, db) = (&bench.state, &*bench.library);
        browse::add_to_prepare(state, db, None, &[path("Bravo")]).unwrap();
        browse::open(state, db, List::Prepare).unwrap();
        open(state, db).unwrap();
        show(state, db, List::Prepare).unwrap();
        let view = search(state, db, "char").unwrap();
        assert_eq!(titles(&view), ["Charlie"]);
        let view = search(state, db, "").unwrap();
        assert_eq!(titles(&view), ["Bravo"], "the list browsed");
    }

    #[test]
    fn a_pick_toggles_a_row_and_a_range_goes_from_the_last_row_picked() {
        let bench = library();
        let (state, db) = (&bench.state, &*bench.library);
        open(state, db).unwrap();
        let view = pick(state, db, 0, QuickPickDto::Toggle).unwrap();
        assert_eq!((picked(&view), view.picked), (vec!["Alpha"], 1));
        let view = pick(state, db, 2, QuickPickDto::Range).unwrap();
        assert_eq!(picked(&view), ["Alpha", "Bravo", "Charlie"]);
        let view = pick(state, db, 1, QuickPickDto::Toggle).unwrap();
        assert_eq!(picked(&view), ["Alpha", "Charlie"], "picked again: out");
        let view = pick(state, db, 3, QuickPickDto::Range).unwrap();
        assert_eq!(picked(&view), TITLES, "from the row picked last");
        let view = pick(state, db, 9, QuickPickDto::Toggle).unwrap();
        assert_eq!(view.picked, 4, "no such row");
    }

    #[test]
    fn the_tracks_in_the_list_are_told_and_cannot_be_picked() {
        let bench = library();
        let (state, db) = (&bench.state, &*bench.library);
        browse::add_to_prepare(state, db, None, &[path("Bravo")]).unwrap();
        let view = open(state, db).unwrap();
        assert_eq!(view.rows.iter().map(|r| r.added).collect::<Vec<_>>(), [false, true, false, false]);
        let view = pick(state, db, 1, QuickPickDto::Toggle).unwrap();
        assert_eq!(view.picked, 0);
        let view = pick_all(state, db).unwrap();
        assert_eq!(picked(&view), ["Alpha", "Charlie", "Delta"]);
    }

    #[test]
    fn the_tracks_picked_stay_picked_from_one_list_to_the_next() {
        let bench = library();
        let (state, db) = (&bench.state, &*bench.library);
        open(state, db).unwrap();
        pick(state, db, 3, QuickPickDto::Toggle).unwrap();
        let view = search(state, db, "alp").unwrap();
        assert_eq!((view.picked, picked(&view)), (1, Vec::<&str>::new()), "picked, not in these rows");
        let view = pick(state, db, 0, QuickPickDto::Toggle).unwrap();
        assert_eq!(view.picked, 2);
    }

    #[test]
    fn adding_puts_the_tracks_picked_at_the_end_in_the_order_picked_and_clears_them() {
        let bench = library();
        let (state, db) = (&bench.state, &*bench.library);
        open(state, db).unwrap();
        pick(state, db, 2, QuickPickDto::Toggle).unwrap();
        pick(state, db, 0, QuickPickDto::Toggle).unwrap();
        let done = add(state, db, None, None).unwrap();
        assert_eq!(done.added, 2);
        assert_eq!((done.quick_add.picked, done.quick_add.rows.iter().filter(|r| r.added).count()), (0, 2));
        assert_eq!(paths(db, HandList::Prepare).unwrap(), [path("Charlie"), path("Alpha")]);
        let again = add(state, db, None, None).unwrap();
        assert_eq!(again.added, 0, "nothing picked");
    }

    #[test]
    fn a_row_added_by_itself_leaves_the_tracks_picked_and_cannot_go_in_twice() {
        let bench = library();
        let (state, db) = (&bench.state, &*bench.library);
        open(state, db).unwrap();
        pick(state, db, 0, QuickPickDto::Toggle).unwrap();
        pick(state, db, 1, QuickPickDto::Toggle).unwrap();
        let done = add(state, db, None, Some(1)).unwrap();
        assert_eq!((done.added, picked(&done.quick_add)), (1, vec!["Alpha"]));
        assert_eq!(add(state, db, None, Some(1)).unwrap().added, 0, "in it already");
        assert_eq!(paths(db, HandList::Prepare).unwrap(), [path("Bravo")]);
    }

    #[test]
    fn the_window_shows_the_rows_asked_for_and_never_past_the_end() {
        let bench = library();
        let (state, db) = (&bench.state, &*bench.library);
        open(state, db).unwrap();
        let view = window(state, db, 1, 2).unwrap();
        assert_eq!((view.first, titles(&view)), (1, vec!["Bravo", "Charlie"]));
        let view = window(state, db, 3, 3).unwrap();
        assert_eq!((view.first, titles(&view)), (1, vec!["Bravo", "Charlie", "Delta"]), "kept in the list");
        assert_eq!(view.count, 4);
    }

    #[test]
    fn the_tracks_picked_are_let_go_together() {
        let bench = library();
        let (state, db) = (&bench.state, &*bench.library);
        open(state, db).unwrap();
        pick_all(state, db).unwrap();
        assert_eq!(clear(state, db).unwrap().picked, 0);
    }

    #[test]
    fn a_crate_filled_by_hand_takes_the_tracks_and_the_list_shown_follows_it() {
        let bench = library();
        let (state, db) = (&bench.state, &*bench.library);
        let id = db.create_crate("Warm-up").unwrap();
        browse::crates_changed(state, db, None).unwrap();
        browse::open(state, db, List::Crate(id)).unwrap();
        open(state, db).unwrap();
        pick(state, db, 3, QuickPickDto::Toggle).unwrap();
        add(state, db, None, None).unwrap();
        assert_eq!(paths(db, HandList::Crate(id)).unwrap(), [path("Delta")]);
        assert_eq!(lock(&state.library).browser.count(), 1, "the list shown has it");
    }
}

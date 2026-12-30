//! The library as the DJ browses it: the list shown (a folder, a crate, a set, the prepare
//! list…) or the whole library, searched, sorted and selected, held whole here while the
//! interface draws only the rows it shows ([`Browser::window`]). A search keeps the order
//! sorted, so a key typed only filters; a sort runs when the sort or the rows change. The
//! lists of the side panel are here too: the crates, the sets, the prepare list, the tracks
//! from elsewhere. Nothing is read from the disk here: what a list holds is given.

mod lists;
mod selection;
mod sort;
#[cfg(test)]
mod tests;

pub use lists::{Focus, Shelf};
pub use selection::Pick;
pub use sort::{Column, Sort};

use crate::catalogue::{search_words, Catalogue, Track, TrackId, Tracks};
use crate::db::{Crate, CrateId, HistorySession, SessionId, TrackRecord};
use crate::duplicates::{keep_order, song_key};
use crate::mix::{MixReference, Rank};
use lists::Elsewhere;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

/// Rows a page of the list moves by.
pub const PAGE: i64 = 12;

/// The list browsed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum List {
    Folder(PathBuf),
    #[default]
    Prepare,
    /// The whole library as one flat list, a song's duplicates merged: the track of each song
    /// the DJ did the most with, else the best file ([`keep_order`]).
    Collection,
    /// The tracks of the library under none of the music folders.
    Elsewhere,
    Crate(CrateId),
    History(SessionId),
}

impl List {
    /// Whether the list has an order of its own, shown in its rows; a crate's depends on it
    /// (`Browser::ordered`).
    pub fn ordered(&self) -> bool {
        matches!(self, List::History(_) | List::Prepare)
    }
}

/// Where a search looks: the list browsed, or every track of the library analysed, a song's
/// duplicates merged.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(rename = "SearchScope"))]
pub enum Scope {
    #[default]
    List,
    Library,
}

/// A row of a list: its track, and when it was played in a set (one track played twice in a
/// set is two rows).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Entry {
    pub track: TrackId,
    pub played_at_ms: Option<i64>,
}

/// A row as it is shown.
#[derive(Debug, Clone, Copy)]
pub struct Row<'a> {
    pub entry: Entry,
    pub track: &'a Track,
    /// Its place in its list, from 1, in a list with an order of its own.
    pub position: Option<usize>,
    pub selected: bool,
    /// Played in the set going on.
    pub played: bool,
    /// Under none of the music folders.
    pub elsewhere: bool,
    /// Found by a search near what was typed, a slip of the finger away (see `fuzzy`): after
    /// those found as typed.
    pub near: bool,
}

/// The rows on the screen: `count` from the `first`, once it followed the cursor to where it was
/// after `cursor_moves`.
#[derive(Debug, Clone, Copy)]
struct Sight {
    first: usize,
    count: usize,
    cursor_moves: u64,
}

impl Sight {
    fn holds(&self, row: usize) -> bool {
        (self.first..self.first + self.count).contains(&row)
    }
}

#[derive(Default)]
pub struct Browser {
    catalogue: Catalogue,
    roots: Vec<PathBuf>,
    crates: Vec<Crate>,
    sessions: Vec<HistorySession>,
    prepare: Vec<TrackId>,
    elsewhere: Elsewhere,
    tonight: HashSet<TrackId>,
    source: List,
    /// The rows of the list browsed, in its own order.
    list: Vec<Entry>,
    /// The rows of a folder or of the tracks from elsewhere as they are read, before a song's
    /// duplicates are merged into `list`.
    held: Vec<Entry>,
    /// The tracks of `held` by their song.
    held_songs: HashMap<String, Vec<TrackId>>,
    scope: Scope,
    /// The rows of the whole library, while it is shown or searched.
    library: Vec<Entry>,
    /// The tracks of the whole library by their song, while it is shown or searched.
    songs: HashMap<String, Vec<TrackId>>,
    filter: String,
    words: Vec<String>,
    sort: Sort,
    mix: Option<MixReference>,
    /// Each row's rank, while sorted by `Mix`.
    ranks: Vec<Rank>,
    /// The rows of the scope in their sorted order, by index.
    sorted: Vec<u32>,
    /// Those of them the search finds: the rows shown, those found as typed first, then those
    /// found near it, from `near_from` on.
    shown: Vec<u32>,
    near_from: usize,
    cursor: Option<Entry>,
    /// Where the cursor is among the rows shown, found again at each change.
    cursor_at: Option<usize>,
    /// Moved each time the cursor goes to another row.
    cursor_moves: u64,
    /// What the DJ sees of the rows shown, once the interface told it.
    sight: Option<Sight>,
    /// Where the cursor was among the rows shown when the DJ last put it or saw it.
    cursor_seen_at: Option<usize>,
    /// Moved each time another list is shown, or the list is searched, sorted or scoped.
    listed: u64,
    picked: HashSet<Entry>,
    anchor: Option<Entry>,
    focus: Focus,
    pointed: Shelf,
    reference: usize,
    window: (usize, usize),
    revision: u64,
    lists_revision: u64,
    seq: u64,
}

/// The lists a track belongs to by what it is, not by where its file is: the smart crates it
/// matches, in their order, and its song, which its duplicates share.
#[derive(PartialEq)]
struct Belongs {
    smart: Vec<bool>,
    song: Option<String>,
}

impl Belongs {
    /// A track the library does not know, `smart` crates kept.
    fn nowhere(smart: usize) -> Self {
        Self { smart: vec![false; smart], song: None }
    }
}

impl Browser {
    /// The library as the database holds it all.
    pub fn load(&mut self, tracks: Tracks) {
        self.catalogue.load(tracks);
        self.find_elsewhere();
        self.count_smart_crates();
        self.lists_changed();
        if self.whole_library() {
            self.library = self.analysed();
        }
        self.remake();
    }

    /// What the library knows of one track, analysed or changed: in the lists it now belongs
    /// to, those shown and the counts of the side panel, at once.
    pub fn put(&mut self, record: TrackRecord) {
        let before = match self.catalogue.find(&record.path) {
            Some(id) => self.belongs(id),
            None => Belongs::nowhere(self.crates.iter().filter(|c| c.rules.is_some()).count()),
        };
        let id = self.catalogue.put(record);
        let placed = self.place(id);
        let now = self.belongs(id);
        let smart = self.crates.iter_mut().filter(|c| c.rules.is_some());
        for (c, (was, is)) in smart.zip(before.smart.iter().zip(&now.smart)) {
            c.track_count = (c.track_count + usize::from(*is)).saturating_sub(usize::from(*was));
        }
        if placed || before != now {
            self.lists_changed();
        }
        let shown_moved = match self.source {
            List::Elsewhere => placed,
            List::Crate(shown) => {
                let at = self.crates.iter().filter(|c| c.rules.is_some()).position(|c| c.id == shown);
                at.is_some_and(|at| before.smart[at] != now.smart[at])
            }
            _ => false,
        };
        if shown_moved {
            self.rederive();
        } else if self.merging() && self.merge_again(id, &before.song, &now.song) && !self.whole_library() {
            self.resort();
            return self.changed();
        }
        if self.whole_library() && before.song != now.song {
            Self::move_song(&mut self.songs, id, before.song.as_deref(), now.song.as_deref());
        }
        // a song's duplicates merged: the one kept may be another now
        if self.whole_library() {
            let others = |song: &Option<String>| {
                let group = song.as_ref().and_then(|song| self.songs.get(song));
                group.is_some_and(|group| group.iter().any(|&other| other != id))
            };
            if others(&before.song) || others(&now.song) {
                self.library = self.analysed();
                self.resort();
                return self.changed();
            }
        }
        if self.whole_library()
            && self.catalogue.get(id).analysed()
            && !self.library.iter().any(|e| e.track == id)
        {
            self.library.push(Entry { track: id, played_at_ms: None });
            if let (Some(mix), Column::Mix) = (&self.mix, self.sort.column) {
                let rank = self.rank(mix, id);
                self.ranks.push(rank);
            }
            self.sorted.push(self.library.len() as u32 - 1);
            self.reposition(self.library.len() as u32 - 1);
            return self.changed();
        }
        let rows: Vec<u32> =
            self.rows().iter().enumerate().filter(|(_, e)| e.track == id).map(|(at, _)| at as u32).collect();
        for &row in &rows {
            self.reposition(row);
        }
        if !rows.is_empty() {
            self.changed();
        }
    }

    /// The tracks at `paths` out of the library.
    pub fn forget(&mut self, paths: &[String]) {
        for path in paths {
            if let Some(id) = self.catalogue.forget(path) {
                self.place(id);
            }
        }
        self.count_smart_crates();
        self.lists_changed();
        if self.whole_library() {
            self.library = self.analysed();
        }
        self.remake();
    }

    /// The tracks played in the set going on.
    pub fn set_tonight<'p>(&mut self, paths: impl IntoIterator<Item = &'p str>) {
        let tonight: HashSet<TrackId> =
            paths.into_iter().filter_map(|path| self.catalogue.find(path)).collect();
        if tonight != self.tonight {
            self.tonight = tonight;
            if self.sort.column == Column::Mix {
                self.resort();
            }
            self.changed();
        }
    }

    pub fn catalogue(&self) -> &Catalogue {
        &self.catalogue
    }

    /// The track at `path`, listed without a record if it is not in the library.
    pub fn track_id(&mut self, path: &str) -> TrackId {
        self.catalogue.id(path)
    }

    /// The first `limit` tracks of the library a search for `text` finds, by the rule of the
    /// lists' searches: those that hold it as typed, then those near it.
    pub fn search(&self, text: &str, limit: usize) -> Vec<&Track> {
        let words = search_words(text);
        let tracks = self.catalogue.ids().map(|id| self.catalogue.get(id)).filter(|track| track.analysed());
        let mut found: Vec<(usize, &Track)> =
            tracks.filter_map(|track| Some((track.slips(&words)?, track))).collect();
        // stable: as typed (no slip) first, the library's order kept among those as far
        found.sort_by_key(|&(slips, _)| slips);
        found.into_iter().map(|(_, track)| track).take(limit).collect()
    }

    /// Rows of the tracks at `paths`, each played when it says (a set's).
    pub fn entries(&mut self, paths: impl IntoIterator<Item = (String, Option<i64>)>) -> Vec<Entry> {
        let entry = |(path, played_at_ms): (String, Option<i64>)| Entry {
            track: self.catalogue.id(&path),
            played_at_ms,
        };
        paths.into_iter().map(entry).collect()
    }

    /// Shows `source`, whose rows are `rows` (the collection's are the library's own): the
    /// whole list, nothing searched or picked, in the list's own order if it has one.
    pub fn show(&mut self, source: List, rows: Vec<Entry>) {
        self.source = source;
        self.list = self.merged(rows);
        self.picked.clear();
        self.anchor = None;
        self.scope = Scope::List;
        self.library = if self.whole_library() { self.analysed() } else { Vec::new() };
        self.filter.clear();
        self.words.clear();
        if self.ordered() {
            self.sort = Sort { column: Column::Order, descending: false };
        } else if self.sort.column == Column::Order {
            self.sort = Sort { column: Column::Title, descending: false };
        }
        self.resort();
        self.list_changed();
    }

    /// The list shown read again, `rows`: searched, sorted and picked as it was.
    pub fn refresh(&mut self, rows: Vec<Entry>) {
        self.list = self.merged(rows);
        if !self.whole_library() {
            self.resort();
        }
        self.changed();
    }

    pub fn source(&self) -> &List {
        &self.source
    }

    pub fn scope(&self) -> Scope {
        self.scope
    }

    pub fn filter(&self) -> &str {
        &self.filter
    }

    pub fn sort(&self) -> Sort {
        self.sort
    }

    /// The deck the tracks are compared with.
    pub fn reference(&self) -> usize {
        self.reference
    }

    /// How many rows are shown.
    pub fn count(&self) -> usize {
        self.shown.len()
    }

    /// Whether the selection can be taken out of the list shown: the prepare list's, a crate's
    /// filled by hand.
    pub fn removable(&self) -> bool {
        self.scope == Scope::List
            && match self.source {
                List::Prepare => true,
                List::Crate(id) => self.crate_rules(id).is_none(),
                _ => false,
            }
    }

    /// Whether the list shown has an order of its own, shown in its rows: a crate filled by hand
    /// has the one the DJ gives it.
    pub fn ordered(&self) -> bool {
        self.keeps_order(&self.source)
    }

    /// Whether `source` has an order of its own.
    pub fn keeps_order(&self, source: &List) -> bool {
        match source {
            List::Crate(id) => self.crate_rules(*id).is_none(),
            _ => source.ordered(),
        }
    }

    /// Whether the rows may be dragged to another place: the prepare list's or a crate's filled
    /// by hand, in its order.
    pub fn reorderable(&self) -> bool {
        matches!(self.source, List::Prepare | List::Crate(_))
            && self.ordered()
            && self.scope == Scope::List
            && self.sort == Sort { column: Column::Order, descending: false }
    }

    /// Searches the rows for every word of `text`: those that hold it as typed, then those a
    /// slip of the finger away (see [`Browser::found`]).
    pub fn set_filter(&mut self, text: &str) {
        self.filter = text.to_owned();
        self.words = search_words(text);
        self.refind();
        self.list_changed();
    }

    /// Searches the list browsed, or the whole library.
    pub fn set_scope(&mut self, scope: Scope) {
        if self.scope == scope {
            return;
        }
        self.scope = scope;
        self.library = if self.whole_library() { self.analysed() } else { Vec::new() };
        self.resort();
        self.list_changed();
    }

    pub fn compare_with(&mut self, deck: usize) {
        if self.reference != deck {
            self.reference = deck;
            self.changed();
        }
    }

    /// Moved each time another list is shown, or the list is searched, sorted or scoped: a
    /// cursor moved meanwhile was not moved within the list.
    pub fn listed(&self) -> u64 {
        self.listed
    }

    /// The rows the interface shows: `count` from the `first`.
    pub fn set_window(&mut self, first: usize, count: usize) {
        if self.window != (first, count) {
            self.window = (first, count);
            self.seq += 1;
        }
    }

    /// The rows on the screen: `count` from the `first`, once it followed the cursor to where it was
    /// after `cursor_moves`.
    pub fn set_sight(&mut self, first: usize, count: usize, cursor_moves: u64) {
        let sight = Sight { first, count, cursor_moves };
        self.sight = (count > 0).then_some(sight);
        if cursor_moves == self.cursor_moves {
            self.cursor_seen_at = self.cursor_at.filter(|&at| sight.holds(at)).or(self.cursor_seen_at);
        }
    }

    /// The first row of the window, within the rows shown: those at the end if the list got
    /// shorter than where the window was.
    pub fn window_first(&self) -> usize {
        self.window.0.min(self.shown.len().saturating_sub(self.window.1))
    }

    /// The rows of the window.
    pub fn window(&self) -> impl Iterator<Item = Row<'_>> {
        let first = self.window_first();
        let last = (first + self.window.1).min(self.shown.len());
        let rows = self.rows();
        let ordered = self.scope == Scope::List && self.ordered();
        let near_from = self.near_from;
        self.shown[first..last].iter().enumerate().map(move |(at, &r)| {
            let entry = rows[r as usize];
            Row {
                near: first + at >= near_from,
                entry,
                track: self.catalogue.get(entry.track),
                position: ordered.then_some(r as usize + 1),
                selected: self.is_selected(entry),
                played: self.tonight.contains(&entry.track),
                elsewhere: self.elsewhere.contains(entry.track),
            }
        })
    }

    /// Moved by every change of what is shown.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Moved by every change of the lists of the side panel.
    pub fn lists_revision(&self) -> u64 {
        self.lists_revision
    }

    /// Moved by every change of what is shown and of the window: what the interface was sent
    /// last is the one with the highest.
    pub fn seq(&self) -> u64 {
        self.seq
    }

    /// Whether the rows are those of the whole library: it is the collection that is shown, or
    /// it is searched from another list.
    fn whole_library(&self) -> bool {
        self.scope == Scope::Library || self.source == List::Collection
    }

    fn rows(&self) -> &[Entry] {
        if self.whole_library() {
            &self.library
        } else {
            &self.list
        }
    }

    fn changed(&mut self) {
        self.cursor_at = self.cursor.and_then(|cursor| self.index_of(cursor));
        self.revision += 1;
        self.seq += 1;
    }

    /// Other rows are shown, or the same in another order the DJ asked for.
    fn list_changed(&mut self) {
        self.listed += 1;
        self.cursor_seen_at = None;
        self.changed();
    }

    fn lists_changed(&mut self) {
        self.lists_revision += 1;
    }

    /// The rows of the whole library: every track analysed, but the duplicates of a song other
    /// than the one kept ([`keep_order`]).
    fn analysed(&mut self) -> Vec<Entry> {
        let (kept, songs) = self.kept();
        self.songs = songs;
        kept.into_iter().map(|track| Entry { track, played_at_ms: None }).collect()
    }

    /// The tracks of the whole library, a song's duplicates merged: the one kept of each, in the
    /// library's order.
    pub fn collection(&self) -> Vec<TrackId> {
        self.kept().0
    }

    /// The tracks analysed but the duplicates of a song other than the one kept, and every
    /// song's tracks.
    fn kept(&self) -> (Vec<TrackId>, HashMap<String, Vec<TrackId>>) {
        let analysed: Vec<TrackId> =
            self.catalogue.ids().filter(|&id| self.catalogue.get(id).analysed()).collect();
        let songs = self.by_song(&analysed);
        let hidden = self.hidden(&songs);
        let shown = analysed.into_iter().filter(|id| !hidden.contains(id)).collect();
        (shown, songs)
    }

    /// The `tracks` by their song, those without one apart.
    fn by_song(&self, tracks: &[TrackId]) -> HashMap<String, Vec<TrackId>> {
        let mut songs: HashMap<String, Vec<TrackId>> = HashMap::new();
        for &id in tracks {
            if let Some(song) = self.song(id) {
                songs.entry(song).or_default().push(id);
            }
        }
        songs
    }

    /// The tracks of `songs` that are duplicates of another, other than the one kept of each.
    fn hidden(&self, songs: &HashMap<String, Vec<TrackId>>) -> HashSet<TrackId> {
        let mut hidden = HashSet::new();
        for group in songs.values().filter(|group| group.len() > 1) {
            let kept = group.iter().copied().max_by(|&a, &b| self.keep_order(a, b));
            hidden.extend(group.iter().copied().filter(|&id| Some(id) != kept));
        }
        hidden
    }

    /// Whether the list shown merges a song's duplicates: a folder, which holds the folders
    /// within it, and the tracks from elsewhere, where one song can come in several places.
    fn merging(&self) -> bool {
        matches!(self.source, List::Folder(_) | List::Elsewhere)
    }

    /// `rows` as the list shown holds them: a song's duplicates merged, as in the collection
    /// (once analysed; a track not is shown as it is), where it merges them.
    fn merged(&mut self, rows: Vec<Entry>) -> Vec<Entry> {
        if !self.merging() {
            self.held.clear();
            self.held_songs.clear();
            return rows;
        }
        let tracks: Vec<TrackId> = rows.iter().map(|e| e.track).collect();
        self.held_songs = self.by_song(&tracks);
        self.held = rows;
        self.unmerged()
    }

    /// The rows held, but the duplicates of a song other than the one kept.
    fn unmerged(&self) -> Vec<Entry> {
        let hidden = self.hidden(&self.held_songs);
        self.held.iter().copied().filter(|e| !hidden.contains(&e.track)).collect()
    }

    /// The rows made again from what is held, their tracks changed.
    fn remerge(&mut self) {
        if self.merging() {
            let rows = std::mem::take(&mut self.held);
            self.list = self.merged(rows);
        }
    }

    /// The track `id` of the list shown, its song `now` rather than `before`, or changed in
    /// what keeps it in view: the list merged again if it has duplicates there. Whether it did.
    fn merge_again(&mut self, id: TrackId, before: &Option<String>, now: &Option<String>) -> bool {
        if !self.held.iter().any(|e| e.track == id) {
            return false;
        }
        if before != now {
            Self::move_song(&mut self.held_songs, id, before.as_deref(), now.as_deref());
        }
        let others = |song: &Option<String>| {
            let group = song.as_ref().and_then(|song| self.held_songs.get(song));
            group.is_some_and(|group| group.iter().any(|&other| other != id))
        };
        if !(others(before) || others(now)) {
            return false;
        }
        self.list = self.unmerged();
        true
    }

    /// The song of the track `id`, if it is analysed and read.
    fn song(&self, id: TrackId) -> Option<String> {
        self.catalogue.get(id).record.as_ref().filter(|r| r.error.is_none()).and_then(song_key)
    }

    /// Which of the tracks `a` and `b` of a song is kept in view, the greater.
    fn keep_order(&self, a: TrackId, b: TrackId) -> std::cmp::Ordering {
        match (&self.catalogue.get(a).record, &self.catalogue.get(b).record) {
            (Some(a), Some(b)) => keep_order(a, b),
            (a, b) => a.is_some().cmp(&b.is_some()),
        }
    }

    /// The track `id` now of the song `to` rather than `from`, in `songs`.
    fn move_song(
        songs: &mut HashMap<String, Vec<TrackId>>,
        id: TrackId,
        from: Option<&str>,
        to: Option<&str>,
    ) {
        if let Some(group) = from.and_then(|song| songs.get_mut(song)) {
            group.retain(|&other| other != id);
        }
        if let Some(song) = to {
            let group = songs.entry(song.to_owned()).or_default();
            if !group.contains(&id) {
                group.push(id);
            }
        }
    }

    /// The list shown made again, if it is made here: what it holds changed. Whether it is.
    fn rederive(&mut self) -> bool {
        let Some(rows) = self.rows_of(&self.source) else { return false };
        self.refresh(rows);
        true
    }

    /// The rows made again and sorted, their tracks changed.
    fn remake(&mut self) {
        if !self.rederive() {
            self.remerge();
            self.resort();
            self.changed();
        }
    }

    /// The rows the search finds among the sorted ones (see [`Browser::found`]), shown.
    pub(super) fn refind(&mut self) {
        let (shown, near_from) = self.found(&self.sorted);
        self.shown = shown;
        self.near_from = near_from;
    }

    /// Of the rows `sorted`, those the search finds in the scope: those that hold every word
    /// as typed, in their order, then those near it (see `fuzzy`), the fewest slips first; and
    /// where those begin.
    pub(super) fn found(&self, sorted: &[u32]) -> (Vec<u32>, usize) {
        let rows = self.rows();
        let candidates = sorted.iter().map(|&row| (row, rows[row as usize].track));
        let whole = self.whole_library();
        self.search_order(
            candidates.filter(|&(_, id)| !whole || self.catalogue.get(id).analysed()),
            &self.words,
        )
    }

    /// Of the `candidates` (a value and its track), the values of those the search for `words`
    /// finds: as typed first, then near it, and where those begin.
    fn search_order<T>(
        &self,
        candidates: impl Iterator<Item = (T, TrackId)>,
        words: &[String],
    ) -> (Vec<T>, usize) {
        let mut typed = Vec::new();
        let mut near = Vec::new();
        for (value, id) in candidates {
            let track = self.catalogue.get(id);
            if track.matches(words) {
                typed.push(value);
            } else if let Some(slips) = track.slips(words) {
                near.push((slips, value));
            }
        }
        // stable: the rows as many slips away stay in their order
        near.sort_by_key(|&(slips, _)| slips);
        let near_from = typed.len();
        typed.extend(near.into_iter().map(|(_, value)| value));
        (typed, near_from)
    }

    /// The `tracks` a search for `text` finds, in their order: those that hold every word as
    /// typed, then those near it; all of them for no text.
    pub fn narrow(&self, tracks: &[TrackId], text: &str) -> Vec<TrackId> {
        let words = search_words(text);
        self.search_order(tracks.iter().map(|&id| (id, id)), &words).0
    }

    /// `tracks` sorted by their titles.
    pub fn sort_by_title(&self, tracks: &mut [TrackId]) {
        tracks.sort_by(|&a, &b| self.catalogue.get(a).sorted.title.cmp(&self.catalogue.get(b).sorted.title));
    }
}

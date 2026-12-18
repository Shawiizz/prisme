//! Library database (SQLite): tracks and their analysis and tags ([`tracks`]), the
//! corrections made by hand ([`edits`]), cues, cover thumbnails, waveforms, crates, history of
//! the sets, prepare list. The library is searched in memory (`catalogue`).

mod covers;
mod crates;
mod cues;
mod edits;
mod history;
mod identity;
mod marks;
mod prepare;
mod tracks;
mod waveforms;

pub use crates::{Crate, CrateId};
pub use edits::{GridEdit, TrackEdits};
pub use history::{HistoryPlay, HistorySession, SessionId};
pub use marks::{TrackMarks, MAX_RATING};
pub use tracks::{RecordVersion, TrackEntry, TrackRecord, TAGS_VERSION};

use rusqlite::Connection;
use std::path::Path;
use std::sync::{Mutex, MutexGuard};
use std::time::UNIX_EPOCH;

#[derive(Debug, thiserror::Error)]
pub enum DbError {
    #[error("library database: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("library database: {0}")]
    Io(#[from] std::io::Error),
    #[error("library database: smart crate rules: {0}")]
    Rules(#[from] serde_json::Error),
}

/// Schema changes, applied in order; the database records how many it has seen
/// (`PRAGMA user_version`).
const MIGRATIONS: &[&str] = &[
    "CREATE TABLE tracks (
        path TEXT PRIMARY KEY NOT NULL,
        size INTEGER NOT NULL,
        modified_ms INTEGER NOT NULL,
        analysis_version INTEGER NOT NULL,
        duration_s REAL,
        bpm REAL,
        first_beat_s REAL,
        tempo_confidence REAL,
        key_tonic INTEGER,
        key_minor INTEGER,
        key_confidence REAL,
        tuning_cents REAL,
        error TEXT,
        analyzed_at_ms INTEGER NOT NULL
    ) WITHOUT ROWID;",
    // cues outlive analysis results: they are not in the tracks table
    "CREATE TABLE cues (
        path TEXT NOT NULL,
        slot INTEGER NOT NULL,
        position_s REAL NOT NULL,
        loop_length_s REAL,
        color INTEGER NOT NULL,
        label TEXT NOT NULL,
        PRIMARY KEY (path, slot)
    ) WITHOUT ROWID;",
    "ALTER TABLE tracks ADD COLUMN title TEXT;
     ALTER TABLE tracks ADD COLUMN artist TEXT;
     ALTER TABLE tracks ADD COLUMN album TEXT;
     ALTER TABLE tracks ADD COLUMN genre TEXT;
     ALTER TABLE tracks ADD COLUMN year INTEGER;
     ALTER TABLE tracks ADD COLUMN comment TEXT;
     ALTER TABLE tracks ADD COLUMN tags_version INTEGER NOT NULL DEFAULT 0;
     CREATE TABLE covers (path TEXT PRIMARY KEY NOT NULL, jpeg BLOB NOT NULL) WITHOUT ROWID;
     CREATE VIRTUAL TABLE track_search USING fts5(
         path UNINDEXED, words, tokenize = 'unicode61 remove_diacritics 2'
     );",
    "CREATE TABLE crates (id INTEGER PRIMARY KEY, name TEXT NOT NULL);
     CREATE TABLE crate_tracks (
         crate_id INTEGER NOT NULL REFERENCES crates (id) ON DELETE CASCADE,
         path TEXT NOT NULL,
         added_at_ms INTEGER NOT NULL,
         PRIMARY KEY (crate_id, path)
     );",
    "CREATE TABLE history_sessions (id INTEGER PRIMARY KEY, started_at_ms INTEGER NOT NULL);
     CREATE TABLE history_plays (
         id INTEGER PRIMARY KEY,
         session_id INTEGER NOT NULL REFERENCES history_sessions (id) ON DELETE CASCADE,
         path TEXT NOT NULL,
         deck INTEGER NOT NULL,
         played_at_ms INTEGER NOT NULL
     );
     CREATE INDEX history_plays_by_session ON history_plays (session_id);
     CREATE INDEX history_plays_by_path ON history_plays (path);",
    "CREATE TABLE prepare (path TEXT PRIMARY KEY NOT NULL, position INTEGER NOT NULL) WITHOUT ROWID;",
    "CREATE TABLE track_edits (
         path TEXT PRIMARY KEY NOT NULL,
         bpm REAL,
         first_beat_s REAL,
         key_tonic INTEGER,
         key_minor INTEGER
     ) WITHOUT ROWID;
     -- what is read as a track: the analysis results with the corrections made by hand
     CREATE VIEW track_view AS
         SELECT tracks.*, track_edits.bpm AS edit_bpm, track_edits.first_beat_s AS edit_first_beat_s,
             track_edits.key_tonic AS edit_key_tonic, track_edits.key_minor AS edit_key_minor
         FROM tracks LEFT JOIN track_edits ON track_edits.path = tracks.path;",
    // JSON (crate::smart::SmartRules); NULL for a crate filled by hand
    "ALTER TABLE crates ADD COLUMN rules TEXT;",
    "CREATE TABLE track_marks (
         path TEXT PRIMARY KEY NOT NULL,
         color INTEGER,
         rating INTEGER NOT NULL DEFAULT 0
     ) WITHOUT ROWID;
     DROP VIEW track_view;
     CREATE VIEW track_view AS
         SELECT tracks.*, track_edits.bpm AS edit_bpm, track_edits.first_beat_s AS edit_first_beat_s,
             track_edits.key_tonic AS edit_key_tonic, track_edits.key_minor AS edit_key_minor,
             track_marks.color AS mark_color, COALESCE(track_marks.rating, 0) AS mark_rating,
             (SELECT COUNT(*) FROM history_plays WHERE history_plays.path = tracks.path) AS play_count
         FROM tracks
         LEFT JOIN track_edits ON track_edits.path = tracks.path
         LEFT JOIN track_marks ON track_marks.path = tracks.path;",
    "CREATE TABLE waveforms (
         path TEXT PRIMARY KEY NOT NULL,
         size INTEGER NOT NULL,
         modified_ms INTEGER NOT NULL,
         slices_per_second INTEGER NOT NULL,
         data BLOB NOT NULL
     ) WITHOUT ROWID;",
    // the file's tags hold the track's current tempo and key (see tag_sync)
    "ALTER TABLE tracks ADD COLUMN tags_written INTEGER NOT NULL DEFAULT 0;",
    // the search row of each path: track_search finds its rows by words, not by path
    "CREATE TABLE search_rows (path TEXT PRIMARY KEY NOT NULL, row INTEGER NOT NULL) WITHOUT ROWID;
     INSERT OR REPLACE INTO search_rows (path, row) SELECT path, rowid FROM track_search ORDER BY rowid;
     DELETE FROM track_search WHERE rowid NOT IN (SELECT row FROM search_rows);
     CREATE INDEX crate_tracks_by_path ON crate_tracks (path);",
    // the tempo and key Prisme wrote into the file, its own to write again (see tag_sync);
    // until now it wrote them over whatever the file held
    "ALTER TABLE tracks ADD COLUMN tag_bpm REAL;
     ALTER TABLE tracks ADD COLUMN tag_key TEXT;
     UPDATE tracks SET (tag_bpm, tag_key) = (
         SELECT COALESCE(edit_bpm, bpm),
             CASE COALESCE(edit_key_minor, key_minor)
                 WHEN 0 THEN CASE COALESCE(edit_key_tonic, key_tonic) WHEN 0 THEN 'C' WHEN 1 THEN 'Db' WHEN 2 THEN 'D' WHEN 3 THEN 'Eb' WHEN 4 THEN 'E' WHEN 5 THEN 'F' WHEN 6 THEN 'F#' WHEN 7 THEN 'G' WHEN 8 THEN 'Ab' WHEN 9 THEN 'A' WHEN 10 THEN 'Bb' WHEN 11 THEN 'B' END
                 WHEN 1 THEN CASE COALESCE(edit_key_tonic, key_tonic) WHEN 0 THEN 'Cm' WHEN 1 THEN 'C#m' WHEN 2 THEN 'Dm' WHEN 3 THEN 'Ebm' WHEN 4 THEN 'Em' WHEN 5 THEN 'Fm' WHEN 6 THEN 'F#m' WHEN 7 THEN 'Gm' WHEN 8 THEN 'G#m' WHEN 9 THEN 'Am' WHEN 10 THEN 'Bbm' WHEN 11 THEN 'Bm' END
             END
         FROM track_view WHERE track_view.path = tracks.path
     ) WHERE tags_written = 1;",
    // what tells a file again elsewhere (see identity): the identity of its audio, kept
    // after the track is forgotten as its cues are, and its size and time
    "CREATE TABLE audio_ids (path TEXT PRIMARY KEY NOT NULL, audio_id INTEGER NOT NULL) WITHOUT ROWID;
     CREATE INDEX audio_ids_by_id ON audio_ids (audio_id);
     CREATE INDEX tracks_by_stamp ON tracks (size, modified_ms);",
    // the tempo and key Prisme wrote go out of `tracks` (its columns stay, unused), whose
    // rows go with their files: they follow a file renamed as its cues do
    "CREATE TABLE written_tags (path TEXT PRIMARY KEY NOT NULL, bpm REAL, key TEXT) WITHOUT ROWID;
     INSERT INTO written_tags
         SELECT path, tag_bpm, tag_key FROM tracks WHERE tag_bpm IS NOT NULL OR tag_key IS NOT NULL;",
    // the library is searched in memory (`catalogue`): its full-text index goes, nothing else
    "DROP TABLE search_rows;
     DROP TABLE track_search;",
    // whether the bars are where the kick's comebacks say (prisme_analysis::Tempo::bars_sure)
    "ALTER TABLE tracks ADD COLUMN bars_sure INTEGER NOT NULL DEFAULT 1;",
    // an imported grid's beats go where the analysis puts them (edits::GridEdit)
    "ALTER TABLE track_edits ADD COLUMN beats_from_analysis INTEGER NOT NULL DEFAULT 0;
     DROP VIEW track_view;
     CREATE VIEW track_view AS
         SELECT tracks.*, track_edits.bpm AS edit_bpm, track_edits.first_beat_s AS edit_first_beat_s,
             track_edits.beats_from_analysis AS edit_beats_from_analysis,
             track_edits.key_tonic AS edit_key_tonic, track_edits.key_minor AS edit_key_minor,
             track_marks.color AS mark_color, COALESCE(track_marks.rating, 0) AS mark_rating,
             (SELECT COUNT(*) FROM history_plays WHERE history_plays.path = tracks.path) AS play_count
         FROM tracks
         LEFT JOIN track_edits ON track_edits.path = tracks.path
         LEFT JOIN track_marks ON track_marks.path = tracks.path;",
    // a grid whose tempo changes: its anchors (edits::GridEdit)
    "ALTER TABLE track_edits ADD COLUMN anchors BLOB;
     DROP VIEW track_view;
     CREATE VIEW track_view AS
         SELECT tracks.*, track_edits.bpm AS edit_bpm, track_edits.first_beat_s AS edit_first_beat_s,
             track_edits.anchors AS edit_anchors,
             track_edits.beats_from_analysis AS edit_beats_from_analysis,
             track_edits.key_tonic AS edit_key_tonic, track_edits.key_minor AS edit_key_minor,
             track_marks.color AS mark_color, COALESCE(track_marks.rating, 0) AS mark_rating,
             (SELECT COUNT(*) FROM history_plays WHERE history_plays.path = tracks.path) AS play_count
         FROM tracks
         LEFT JOIN track_edits ON track_edits.path = tracks.path
         LEFT JOIN track_marks ON track_marks.path = tracks.path;",
    // the anchors of a track whose tempo drifts, as analysed (prisme_analysis::drift)
    "ALTER TABLE tracks ADD COLUMN anchors BLOB;
     DROP VIEW track_view;
     CREATE VIEW track_view AS
         SELECT tracks.*, track_edits.bpm AS edit_bpm, track_edits.first_beat_s AS edit_first_beat_s,
             track_edits.anchors AS edit_anchors,
             track_edits.beats_from_analysis AS edit_beats_from_analysis,
             track_edits.key_tonic AS edit_key_tonic, track_edits.key_minor AS edit_key_minor,
             track_marks.color AS mark_color, COALESCE(track_marks.rating, 0) AS mark_rating,
             (SELECT COUNT(*) FROM history_plays WHERE history_plays.path = tracks.path) AS play_count
         FROM tracks
         LEFT JOIN track_edits ON track_edits.path = tracks.path
         LEFT JOIN track_marks ON track_marks.path = tracks.path;",
    // a crate's tracks in the order the DJ gives them, at first the order they were added in
    "ALTER TABLE crate_tracks ADD COLUMN position INTEGER NOT NULL DEFAULT 0;
     UPDATE crate_tracks SET position = (
         SELECT COUNT(*) FROM crate_tracks AS earlier
         WHERE earlier.crate_id = crate_tracks.crate_id
             AND (earlier.added_at_ms, earlier.rowid) <= (crate_tracks.added_at_ms, crate_tracks.rowid)
     );",
    // how many cues each track has: of a song's duplicates, the one the DJ set is kept in view
    "DROP VIEW track_view;
     CREATE VIEW track_view AS
         SELECT tracks.*, track_edits.bpm AS edit_bpm, track_edits.first_beat_s AS edit_first_beat_s,
             track_edits.anchors AS edit_anchors,
             track_edits.beats_from_analysis AS edit_beats_from_analysis,
             track_edits.key_tonic AS edit_key_tonic, track_edits.key_minor AS edit_key_minor,
             track_marks.color AS mark_color, COALESCE(track_marks.rating, 0) AS mark_rating,
             (SELECT COUNT(*) FROM history_plays WHERE history_plays.path = tracks.path) AS play_count,
             (SELECT COUNT(*) FROM cues WHERE cues.path = tracks.path) AS cue_count
         FROM tracks
         LEFT JOIN track_edits ON track_edits.path = tracks.path
         LEFT JOIN track_marks ON track_marks.path = tracks.path;",
    // Prisme no longer writes into files' tags: what it kept for that goes. A genre given by
    // hand is kept with the marks, over the file's own ("" for none).
    "DROP TABLE written_tags;
     ALTER TABLE tracks DROP COLUMN tags_written;
     ALTER TABLE tracks DROP COLUMN tag_bpm;
     ALTER TABLE tracks DROP COLUMN tag_key;
     ALTER TABLE track_marks ADD COLUMN genre TEXT;
     DROP VIEW track_view;
     CREATE VIEW track_view AS
         SELECT tracks.*, track_edits.bpm AS edit_bpm, track_edits.first_beat_s AS edit_first_beat_s,
             track_edits.anchors AS edit_anchors,
             track_edits.beats_from_analysis AS edit_beats_from_analysis,
             track_edits.key_tonic AS edit_key_tonic, track_edits.key_minor AS edit_key_minor,
             track_marks.color AS mark_color, COALESCE(track_marks.rating, 0) AS mark_rating,
             track_marks.genre AS mark_genre,
             (SELECT COUNT(*) FROM history_plays WHERE history_plays.path = tracks.path) AS play_count,
             (SELECT COUNT(*) FROM cues WHERE cues.path = tracks.path) AS cue_count
         FROM tracks
         LEFT JOIN track_edits ON track_edits.path = tracks.path
         LEFT JOIN track_marks ON track_marks.path = tracks.path;",
];

pub fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

/// `order` with `placed` taken out of it and put back before `before` (`None`: at the end), in
/// their order; `None` when `before` is one of them, nothing to move.
fn placed_before(order: Vec<String>, placed: Vec<String>, before: Option<String>) -> Option<Vec<String>> {
    if before.as_ref().is_some_and(|before| placed.contains(before)) {
        return None;
    }
    let mut order: Vec<String> = order.into_iter().filter(|p| !placed.contains(p)).collect();
    let at = before.and_then(|before| order.iter().position(|p| *p == before)).unwrap_or(order.len());
    order.splice(at..at, placed);
    Some(order)
}

/// The key a path is stored under.
pub fn path_key(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

/// Identifies one version of a file: when it changes, stored results are stale.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FileStamp {
    pub size: u64,
    pub modified_ms: i64,
}

impl FileStamp {
    pub fn of(path: &Path) -> std::io::Result<Self> {
        Ok(Self::from_metadata(&std::fs::metadata(path)?))
    }

    pub fn from_metadata(meta: &std::fs::Metadata) -> Self {
        let modified_ms = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_millis() as i64);
        Self { size: meta.len(), modified_ms }
    }
}

pub struct LibraryDb {
    conn: Mutex<Connection>,
}

impl LibraryDb {
    /// Opens (or creates) the database file.
    pub fn open(path: &Path) -> Result<Self, DbError> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        Self::init(Connection::open(path)?)
    }

    pub fn open_in_memory() -> Result<Self, DbError> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(mut conn: Connection) -> Result<Self, DbError> {
        // WAL: readers (the UI) are not blocked by the analysis writing
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        conn.pragma_update(None, "foreign_keys", true)?;
        // room for every statement of the library, of which there are more than the default 16
        conn.set_prepared_statement_cache_capacity(64);
        let applied: i64 = conn.pragma_query_value(None, "user_version", |r| r.get(0))?;
        // each migration whole or not at all: one cut short by a crash is run again
        for (i, sql) in MIGRATIONS.iter().enumerate().skip(applied as usize) {
            let tx = conn.transaction()?;
            tx.execute_batch(sql)?;
            tx.pragma_update(None, "user_version", i as i64 + 1)?;
            tx.commit()?;
        }
        Ok(Self { conn: Mutex::new(conn) })
    }

    fn conn(&self) -> MutexGuard<'_, Connection> {
        self.conn.lock().unwrap_or_else(|e| e.into_inner())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The schema when Prisme wrote the tempo and key into the files' tags.
    const TAG_WRITING_SCHEMA: usize = 22;

    #[test]
    fn reopening_keeps_the_data_and_the_schema() {
        let dir = std::env::temp_dir().join(format!("prisme-db-test-{}", std::process::id()));
        let file = dir.join("library.sqlite");
        {
            let db = LibraryDb::open(&file).unwrap();
            db.save(&TrackRecord::failed(
                Path::new("y.mp3"),
                FileStamp { size: 1, modified_ms: 2 },
                "x".into(),
            ))
            .unwrap();
        }
        let db = LibraryDb::open(&file).unwrap();
        assert_eq!(db.track_count().unwrap(), 1);
        drop(db);
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn a_library_of_0_4_0_loses_its_search_index_and_nothing_else() {
        // the schema of Prisme 0.4.0, which indexed each track for a full-text search
        let conn = Connection::open_in_memory().unwrap();
        for sql in &MIGRATIONS[..15] {
            conn.execute_batch(sql).unwrap();
        }
        conn.pragma_update(None, "user_version", 15).unwrap();
        conn.execute_batch(
            "INSERT INTO tracks (path, size, modified_ms, analysis_version, analyzed_at_ms, title)
                 VALUES ('C:/Music/a.mp3', 1, 2, 1, 3, 'Strobe');
             INSERT INTO track_search (path, words) VALUES ('C:/Music/a.mp3', 'Strobe a');
             INSERT INTO search_rows (path, row) VALUES ('C:/Music/a.mp3', last_insert_rowid());
             INSERT INTO cues (path, slot, position_s, color, label) VALUES ('C:/Music/a.mp3', 1, 2.5, 0, '');",
        )
        .unwrap();
        let db = LibraryDb::init(conn).unwrap();
        let tables: Vec<String> = {
            let conn = db.conn();
            let mut stmt = conn.prepare("SELECT name FROM sqlite_master WHERE name LIKE '%search%'").unwrap();
            stmt.query_map([], |r| r.get(0)).unwrap().collect::<Result<_, _>>().unwrap()
        };
        assert_eq!(tables, Vec::<String>::new(), "the index and its own tables gone");
        let version: i64 = db.conn().pragma_query_value(None, "user_version", |r| r.get(0)).unwrap();
        assert_eq!(version, MIGRATIONS.len() as i64);
        let track = db.get(Path::new("C:/Music/a.mp3")).unwrap().unwrap();
        assert_eq!(track.tags.title.as_deref(), Some("Strobe"));
        assert_eq!(db.cues(Path::new("C:/Music/a.mp3")).unwrap().len(), 1);
        db.save(&track).unwrap();
        db.relocate(Path::new("C:/Music/a.mp3"), Path::new("C:/Music/b.mp3")).unwrap();
        db.forget(&["C:/Music/b.mp3".into()]).unwrap();
        assert_eq!(db.cues(Path::new("C:/Music/b.mp3")).unwrap().len(), 1, "written without an index");
    }

    #[test]
    fn a_library_made_when_prisme_wrote_into_tags_opens_without_what_it_kept_for_that() {
        let conn = Connection::open_in_memory().unwrap();
        for sql in &MIGRATIONS[..TAG_WRITING_SCHEMA] {
            conn.execute_batch(sql).unwrap();
        }
        conn.pragma_update(None, "user_version", TAG_WRITING_SCHEMA as i64).unwrap();
        conn.execute_batch(
            "INSERT INTO tracks (path, size, modified_ms, analysis_version, analyzed_at_ms, title, genre,
                     tags_written, tag_bpm, tag_key)
                 VALUES ('C:/Music/a.mp3', 1, 2, 1, 3, 'Strobe', 'Progressive', 1, 124.0, 'Am');
             INSERT INTO written_tags (path, bpm, key) VALUES ('C:/Music/a.mp3', 124.0, 'Am');
             INSERT INTO track_marks (path, color, rating) VALUES ('C:/Music/a.mp3', 255, 4);",
        )
        .unwrap();
        let db = LibraryDb::init(conn).unwrap();
        let columns: Vec<String> = {
            let conn = db.conn();
            let mut stmt = conn.prepare("SELECT name FROM pragma_table_info('tracks')").unwrap();
            stmt.query_map([], |r| r.get(0)).unwrap().collect::<Result<_, _>>().unwrap()
        };
        assert!(!columns.iter().any(|c| c.starts_with("tag") && c != "tags_version"), "{columns:?}");
        let tables: i64 = db
            .conn()
            .query_row("SELECT COUNT(*) FROM sqlite_master WHERE name = 'written_tags'", [], |r| r.get(0))
            .unwrap();
        assert_eq!(tables, 0);
        let path = Path::new("C:/Music/a.mp3");
        let track = db.get(path).unwrap().unwrap();
        assert_eq!(track.tags.title.as_deref(), Some("Strobe"));
        assert_eq!(track.tags.genre.as_deref(), Some("Progressive"));
        assert_eq!((track.marks.color, track.marks.rating), (Some(255), 4));
        db.set_genre(&[path], Some("House")).unwrap();
        assert_eq!(db.get(path).unwrap().unwrap().tags.genre.as_deref(), Some("House"));
        db.save(&track).unwrap();
    }
}

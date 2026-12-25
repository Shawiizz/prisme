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
use tracing::warn;

#[derive(Debug, thiserror::Error)]
pub enum DbError {
    #[error("library database: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("library database: {0}")]
    Io(#[from] std::io::Error),
    #[error("library database: smart crate rules: {0}")]
    Rules(#[from] serde_json::Error),
}

/// The version of [`SCHEMA`], raised at each change of it, which the database keeps (`PRAGMA
/// user_version`).
const SCHEMA_VERSION: i64 = 23;
const SCHEMA: &str = "
CREATE TABLE tracks (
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
    analyzed_at_ms INTEGER NOT NULL,
    title TEXT,
    artist TEXT,
    album TEXT,
    genre TEXT,
    year INTEGER,
    comment TEXT,
    tags_version INTEGER NOT NULL DEFAULT 0,
    -- whether the bars are where the kick's comebacks say (prisme_analysis::Tempo::bars_sure)
    bars_sure INTEGER NOT NULL DEFAULT 1,
    -- those of a track whose tempo drifts, as analysed (prisme_analysis::drift)
    anchors BLOB
) WITHOUT ROWID;
CREATE INDEX tracks_by_stamp ON tracks (size, modified_ms);

-- what is made by hand outlives the analysis of its track, and its file
CREATE TABLE cues (
    path TEXT NOT NULL,
    slot INTEGER NOT NULL,
    position_s REAL NOT NULL,
    loop_length_s REAL,
    color INTEGER NOT NULL,
    label TEXT NOT NULL,
    PRIMARY KEY (path, slot)
) WITHOUT ROWID;
CREATE TABLE track_edits (
    path TEXT PRIMARY KEY NOT NULL,
    bpm REAL,
    first_beat_s REAL,
    key_tonic INTEGER,
    key_minor INTEGER,
    -- an imported grid's beats go where the analysis puts them
    beats_from_analysis INTEGER NOT NULL DEFAULT 0,
    -- those of a grid whose tempo changes
    anchors BLOB
) WITHOUT ROWID;
CREATE TABLE track_marks (
    path TEXT PRIMARY KEY NOT NULL,
    color INTEGER,
    rating INTEGER NOT NULL DEFAULT 0,
    -- over the file's own, empty for none
    genre TEXT
) WITHOUT ROWID;
-- the identity of a track's audio, which tells its file again elsewhere
CREATE TABLE audio_ids (path TEXT PRIMARY KEY NOT NULL, audio_id INTEGER NOT NULL) WITHOUT ROWID;
CREATE INDEX audio_ids_by_id ON audio_ids (audio_id);

CREATE TABLE covers (path TEXT PRIMARY KEY NOT NULL, jpeg BLOB NOT NULL) WITHOUT ROWID;
CREATE TABLE waveforms (
    path TEXT PRIMARY KEY NOT NULL,
    size INTEGER NOT NULL,
    modified_ms INTEGER NOT NULL,
    slices_per_second INTEGER NOT NULL,
    data BLOB NOT NULL
) WITHOUT ROWID;

-- rules: those of a smart crate in JSON (crate::smart::SmartRules), none for one filled by hand
CREATE TABLE crates (id INTEGER PRIMARY KEY, name TEXT NOT NULL, rules TEXT);
CREATE TABLE crate_tracks (
    crate_id INTEGER NOT NULL REFERENCES crates (id) ON DELETE CASCADE,
    path TEXT NOT NULL,
    added_at_ms INTEGER NOT NULL,
    position INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (crate_id, path)
);
CREATE INDEX crate_tracks_by_path ON crate_tracks (path);
CREATE TABLE prepare (path TEXT PRIMARY KEY NOT NULL, position INTEGER NOT NULL) WITHOUT ROWID;

CREATE TABLE history_sessions (id INTEGER PRIMARY KEY, started_at_ms INTEGER NOT NULL);
CREATE TABLE history_plays (
    id INTEGER PRIMARY KEY,
    session_id INTEGER NOT NULL REFERENCES history_sessions (id) ON DELETE CASCADE,
    path TEXT NOT NULL,
    deck INTEGER NOT NULL,
    played_at_ms INTEGER NOT NULL
);
CREATE INDEX history_plays_by_session ON history_plays (session_id);
CREATE INDEX history_plays_by_path ON history_plays (path);

-- what is read as a track: the analysis with what was made by hand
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
    LEFT JOIN track_marks ON track_marks.path = tracks.path;
";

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

/// The version of the library `conn` holds, 0 for none yet.
fn version_of(conn: &Connection) -> Result<i64, DbError> {
    Ok(conn.pragma_query_value(None, "user_version", |r| r.get(0))?)
}

pub struct LibraryDb {
    conn: Mutex<Connection>,
}

impl LibraryDb {
    /// Opens (or creates) the database file. A library of another version is not read: it is set
    /// aside, beside the new one.
    pub fn open(path: &Path) -> Result<Self, DbError> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let mut conn = Connection::open(path)?;
        let version = version_of(&conn)?;
        if ![0, SCHEMA_VERSION].contains(&version) {
            // closed, it holds all of itself: no journal is left beside it
            conn.close().map_err(|(_, e)| e)?;
            let aside = path.with_file_name(format!("library-{version}-{}.sqlite", now_ms()));
            std::fs::rename(path, &aside)?;
            warn!("library of version {version} set aside: {}", aside.display());
            conn = Connection::open(path)?;
        }
        Self::init(conn)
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
        if version_of(&conn)? == 0 {
            let tx = conn.transaction()?;
            tx.execute_batch(SCHEMA)?;
            tx.pragma_update(None, "user_version", SCHEMA_VERSION)?;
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
    fn a_library_of_another_version_is_set_aside() {
        let dir = std::env::temp_dir().join(format!("prisme-db-aside-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("library.sqlite");
        let other = Connection::open(&file).unwrap();
        other.pragma_update(None, "journal_mode", "WAL").unwrap();
        other
            .execute_batch("CREATE TABLE tracks (name TEXT); INSERT INTO tracks VALUES ('Strobe');")
            .unwrap();
        other.pragma_update(None, "user_version", 7).unwrap();
        drop(other);
        let db = LibraryDb::open(&file).unwrap();
        assert_eq!(db.track_count().unwrap(), 0);
        assert_eq!(version_of(&db.conn()).unwrap(), SCHEMA_VERSION);
        drop(db);
        let mut files = std::fs::read_dir(&dir).unwrap().map(|file| file.unwrap().path());
        let aside = files.find(|file| *file != dir.join("library.sqlite")).unwrap();
        assert!(aside.file_name().unwrap().to_string_lossy().starts_with("library-7-"), "{aside:?}");
        assert!(files.all(|file| file == dir.join("library.sqlite")), "no journal left");
        let aside = Connection::open(aside).unwrap();
        let name: String = aside.query_row("SELECT name FROM tracks", [], |r| r.get(0)).unwrap();
        assert_eq!(name, "Strobe");
        drop(aside);
        std::fs::remove_dir_all(dir).ok();
    }
}

//! Exchange with other DJ software: crates (playlists), cue points, saved loops, beat grids,
//! colours and ratings.
//!
//! * [`serato`]: crates of the `_Serato_` folder, markers in the files' tags (import);
//! * [`rekordbox`]: the collection as XML (import and [`export`]);
//! * [`m3u`]: a list as a playlist file (export).
//!
//! [`apply`] merges an import into the library without overwriting anything: what was
//! already set in Prisme stays, so importing again changes nothing.

pub mod export;
pub mod m3u;
pub mod rekordbox;
pub mod serato;

use prisme_grid::BeatGrid;
use prisme_library::{Cue, CueSlot, DbError, GridEdit, LibraryDb, HOT_CUES};
use std::path::{Path, PathBuf};

/// Between the folders of a list and its name, in the name of a crate imported from a list
/// in folders (and back to folders in an export).
pub const FOLDER_SEPARATOR: &str = " / ";

/// Cues closer than this are the same cue (positions are stored to the millisecond).
const SAME_PLACE_S: f64 = 0.002;

#[derive(Debug, Default, PartialEq)]
pub struct Import {
    pub tracks: Vec<ImportedTrack>,
    pub crates: Vec<ImportedCrate>,
}

impl Import {
    /// The import without its beat grids: the tracks keep those of Prisme's analysis.
    pub fn without_grids(mut self) -> Self {
        for track in &mut self.tracks {
            track.grid = None;
        }
        self
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ImportedTrack {
    pub path: PathBuf,
    pub cues: Vec<ImportedCue>,
    /// Its bar 1 on the first beat of a bar.
    pub grid: Option<BeatGrid>,
    /// 0xRRGGBB
    pub color: Option<u32>,
    /// 1 to 5 stars.
    pub rating: Option<u8>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ImportedCue {
    /// The hot cue; `None` for a memory cue (becomes the main cue) or a saved loop
    /// without a slot (takes a free hot cue).
    pub hot: Option<u8>,
    pub position_s: f64,
    pub loop_length_s: Option<f64>,
    /// 0xRRGGBB; 0 for none.
    pub color: u32,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ImportedCrate {
    pub name: String,
    pub paths: Vec<PathBuf>,
}

/// What an import brought.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ImportSummary {
    /// Tracks that got something (cues, grid, colour or rating).
    pub tracks: usize,
    pub cues: usize,
    pub grids: usize,
    /// Crates created or completed.
    pub crates: usize,
    /// Files named by the import that are not on this computer.
    pub missing: usize,
}

/// Merges `import` into the library; see the module documentation.
pub fn apply(db: &LibraryDb, import: &Import) -> Result<ImportSummary, DbError> {
    let mut summary = ImportSummary::default();
    for track in &import.tracks {
        if !track.path.exists() {
            summary.missing += 1;
            continue;
        }
        let cues = apply_cues(db, &track.path, &track.cues)?;
        let grid = apply_grid(db, &track.path, track.grid.clone())?;
        let marked = apply_marks(db, &track.path, track.color, track.rating)?;
        summary.cues += cues;
        summary.grids += grid as usize;
        summary.tracks += (cues > 0 || grid || marked) as usize;
    }
    let existing = db.crates()?;
    for imported in &import.crates {
        let paths: Vec<&Path> = imported.paths.iter().map(PathBuf::as_path).filter(|p| p.exists()).collect();
        summary.missing += imported.paths.len() - paths.len();
        let id = match existing.iter().find(|c| c.name == imported.name && c.rules.is_none()) {
            Some(c) => c.id,
            None => db.create_crate(&imported.name)?,
        };
        db.add_to_crate(id, &paths)?;
        summary.crates += 1;
    }
    Ok(summary)
}

/// Hot cues go to their slot if it is free; saved loops without a slot to the first free
/// one; the first memory cue becomes the main cue if there is none. A cue already at the
/// same place is not added again.
fn apply_cues(db: &LibraryDb, path: &Path, cues: &[ImportedCue]) -> Result<usize, DbError> {
    let mut existing = db.cues(path)?;
    let mut added = 0;
    for imported in cues {
        let same_place = |c: &Cue| {
            !matches!(c.slot, CueSlot::Mark(_))
                && (c.position_s - imported.position_s).abs() < SAME_PLACE_S
                && c.loop_length_s.is_some() == imported.loop_length_s.is_some()
        };
        if existing.iter().any(same_place) {
            continue;
        }
        let taken: Vec<CueSlot> = existing.iter().map(|c| c.slot).collect();
        let free_hot = || (0..HOT_CUES).map(CueSlot::Hot).find(|s| !taken.contains(s));
        let slot = match (imported.hot, imported.loop_length_s) {
            (Some(n), _) if n < HOT_CUES => Some(CueSlot::Hot(n)).filter(|s| !taken.contains(s)),
            (Some(_), _) => None,
            (None, Some(_)) => free_hot(),
            (None, None) => Some(CueSlot::Main).filter(|s| !taken.contains(s)),
        };
        let Some(slot) = slot else { continue };
        let mut cue = match imported.loop_length_s {
            Some(length) => Cue::looped(slot, imported.position_s, length),
            None => Cue::point(slot, imported.position_s),
        };
        if imported.color != 0 {
            cue.color = imported.color;
        }
        cue.label = imported.label.clone();
        db.save_cue(path, &cue)?;
        existing.push(cue);
        added += 1;
    }
    Ok(added)
}

fn apply_grid(db: &LibraryDb, path: &Path, grid: Option<BeatGrid>) -> Result<bool, DbError> {
    let Some(grid) = grid.filter(|g| GridEdit::BPM_RANGE.contains(&g.mean_bpm())) else { return Ok(false) };
    let mut edits = db.edits(path)?;
    if edits.grid.is_some() {
        return Ok(false);
    }
    edits.grid = Some(GridEdit::imported(grid));
    db.save_edits(path, &edits)?;
    Ok(true)
}

fn apply_marks(db: &LibraryDb, path: &Path, color: Option<u32>, rating: Option<u8>) -> Result<bool, DbError> {
    let marks = db.marks(path)?;
    let color = color.filter(|_| marks.color.is_none());
    let rating = rating.filter(|_| marks.rating == 0);
    if let Some(color) = color {
        db.set_color(&[path], Some(color))?;
    }
    if let Some(rating) = rating {
        db.set_rating(&[path], rating)?;
    }
    Ok(color.is_some() || rating.is_some())
}

/// `base` joined with a `/`-separated relative path, with the platform's separators (the
/// form the library stores paths in).
pub(crate) fn join_relative(base: &Path, relative: &str) -> PathBuf {
    relative.split('/').filter(|part| !part.is_empty()).fold(base.to_path_buf(), |path, part| path.join(part))
}

#[cfg(test)]
mod tests {
    use super::*;
    use prisme_analysis::{Tempo, TrackAnalysis};
    use prisme_library::{FileStamp, TrackRecord};
    use prisme_media::TrackTags;

    fn temp_file(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("prisme-import-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(name);
        std::fs::write(&path, b"x").unwrap();
        path
    }

    fn cue(hot: Option<u8>, position_s: f64, loop_length_s: Option<f64>) -> ImportedCue {
        ImportedCue { hot, position_s, loop_length_s, color: 0x112233, label: "x".into() }
    }

    #[test]
    fn an_import_fills_the_gaps_and_keeps_what_is_set() {
        let db = LibraryDb::open_in_memory().unwrap();
        let path = temp_file("a.mp3");
        db.save_cue(&path, &Cue::point(CueSlot::Hot(0), 10.0)).unwrap();
        db.set_rating(&[&path], 2).unwrap();
        let import = Import {
            tracks: vec![
                ImportedTrack {
                    path: path.clone(),
                    cues: vec![
                        cue(Some(0), 1.0, None),
                        cue(Some(1), 2.0, None),
                        cue(None, 3.0, Some(4.0)),
                        cue(None, 0.5, None),
                        cue(None, 0.7, None),
                    ],
                    grid: Some(BeatGrid::steady(125.0, 12.25, true)),
                    color: Some(0xff0000),
                    rating: Some(5),
                },
                ImportedTrack {
                    path: PathBuf::from("Z:/nowhere.mp3"),
                    cues: vec![],
                    grid: None,
                    color: None,
                    rating: None,
                },
            ],
            crates: vec![ImportedCrate {
                name: "Imported".into(),
                paths: vec![path.clone(), PathBuf::from("Z:/x.mp3")],
            }],
        };

        let summary = apply(&db, &import).unwrap();
        assert_eq!(summary, ImportSummary { tracks: 1, cues: 3, grids: 1, crates: 1, missing: 2 });
        let cues = db.cues(&path).unwrap();
        let slots: Vec<_> = cues.iter().map(|c| (c.slot, c.position_s, c.loop_length_s)).collect();
        assert_eq!(
            slots,
            [
                (CueSlot::Main, 0.5, None),
                (CueSlot::Hot(0), 10.0, None),
                (CueSlot::Hot(1), 2.0, None),
                (CueSlot::Hot(2), 3.0, Some(4.0))
            ]
        );
        assert_eq!(cues[2].color, 0x112233);
        let grid = db.edits(&path).unwrap().grid.unwrap();
        assert!((grid.grid.bpm(), (grid.grid.first_beat_s() - 12.25).abs() < 1e-9) == (125.0, true));
        assert_eq!(db.marks(&path).unwrap(), prisme_library::TrackMarks { color: Some(0xff0000), rating: 2 });

        let again = apply(&db, &import).unwrap();
        assert_eq!((again.cues, again.grids, again.tracks), (0, 0, 0), "nothing changes the second time");
        assert_eq!(db.crates().unwrap().len(), 1);
        assert_eq!(db.crate_tracks(db.crates().unwrap()[0].id).unwrap().len(), 1);
    }

    #[test]
    fn an_import_before_the_first_scan_attaches_to_the_tracks_once_scanned_and_wins_over_the_analysis() {
        let db = LibraryDb::open_in_memory().unwrap();
        let path = temp_file("scanned-later.mp3");
        let import = Import {
            tracks: vec![ImportedTrack {
                path: path.clone(),
                cues: vec![cue(Some(0), 1.0, None)],
                grid: Some(BeatGrid::steady(100.0, 0.5, true)),
                color: Some(0xff0000),
                rating: Some(4),
            }],
            crates: vec![ImportedCrate { name: "Imported".into(), paths: vec![path.clone()] }],
        };
        assert!(db.get(&path).unwrap().is_none(), "not scanned");
        let summary = apply(&db, &import).unwrap();
        assert_eq!((summary.tracks, summary.cues, summary.grids, summary.missing), (1, 1, 1, 0));

        let analysis = TrackAnalysis {
            tempo: Some(Tempo { bpm: 124.0, first_beat_s: 0.1, confidence: 1.0, bars_sure: true }),
            key: None,
            anchors: None,
        };
        let stamp = FileStamp::of(&path).unwrap();
        db.save(&TrackRecord::analyzed(&path, stamp, 200.0, analysis, TrackTags::default())).unwrap();

        let track = db.get(&path).unwrap().unwrap();
        assert_eq!((track.marks.color, track.marks.rating, track.cue_count), (Some(0xff0000), 4, 1));
        assert!((track.analysis.tempo.unwrap().bpm - 124.0).abs() < 1e-9);
        assert!((track.effective_analysis().tempo.unwrap().bpm - 100.0).abs() < 0.01, "the grid imported");
        let crate_id = db.crates().unwrap()[0].id;
        assert_eq!(
            db.crate_tracks(crate_id).unwrap()[0].record.as_ref().map(|r| r.path.as_str()),
            Some(track.path.as_str())
        );
    }

    #[test]
    fn an_import_without_its_grids_leaves_the_tracks_theirs() {
        let db = LibraryDb::open_in_memory().unwrap();
        let path = temp_file("b.mp3");
        let import = Import {
            tracks: vec![ImportedTrack {
                path: path.clone(),
                cues: vec![cue(Some(0), 1.0, None)],
                grid: Some(BeatGrid::steady(125.0, 12.25, true)),
                color: None,
                rating: None,
            }],
            crates: vec![],
        };
        let summary = apply(&db, &import.without_grids()).unwrap();
        assert_eq!((summary.cues, summary.grids), (1, 0));
        assert_eq!(db.edits(&path).unwrap().grid, None);
    }

    #[test]
    fn relative_paths_take_the_platform_separators() {
        assert_eq!(
            join_relative(Path::new("C:\\"), "Users/Me//a.mp3"),
            Path::new("C:\\").join("Users").join("Me").join("a.mp3")
        );
    }
}

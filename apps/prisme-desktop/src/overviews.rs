//! The overview of a track of the library list: its waveform, from the library's, in a few
//! hundred points, drawn in its row before the track is loaded (`track_overviews`).

use crate::state::lock;
use prisme_analysis::{envelope, Waveform};
use prisme_library::{FileStamp, LibraryDb};
use std::collections::{HashMap, VecDeque};
use std::path::Path;
use std::sync::{Arc, Mutex};

/// The most points an overview has.
pub const MAX_POINTS: usize = 512;
/// The most tracks asked for at once; those past them are answered as unknown.
pub const MAX_PATHS: usize = 64;
/// How many overviews are kept: computing one is what costs, a few milliseconds.
const KEPT: usize = 2048;

/// A track's file as it was, and the points asked for it.
type Key = (String, FileStamp, usize);

/// The overviews made, the oldest forgotten first.
pub struct Overviews {
    kept: Mutex<Kept>,
    capacity: usize,
}

impl Default for Overviews {
    fn default() -> Self {
        Self::holding(KEPT)
    }
}

#[derive(Default)]
struct Kept {
    overviews: HashMap<Key, Arc<[u8]>>,
    order: VecDeque<Key>,
}

impl Overviews {
    fn holding(capacity: usize) -> Self {
        Self { kept: Mutex::default(), capacity }
    }

    /// The overviews of `paths`, in order, each of `points` points (at least one, at most
    /// [`MAX_POINTS`]): one byte, 1 if the library knows its waveform and 0 if not (unanalysed,
    /// failed, not in the library), then the points of [`overview`], zeros for a track unknown.
    pub fn read(&self, db: &LibraryDb, paths: &[String], points: usize) -> Vec<u8> {
        let points = points.clamp(1, MAX_POINTS);
        let mut bytes = Vec::with_capacity(paths.len().min(MAX_PATHS) * (1 + points * 4));
        for path in paths.iter().take(MAX_PATHS) {
            match self.of(db, path, points) {
                Some(overview) => {
                    bytes.push(1);
                    bytes.extend(&*overview);
                }
                None => {
                    bytes.push(0);
                    bytes.resize(bytes.len() + points * 4, 0);
                }
            }
        }
        bytes
    }

    fn of(&self, db: &LibraryDb, path: &str, points: usize) -> Option<Arc<[u8]>> {
        let stamp = FileStamp::of(Path::new(path)).ok()?;
        let key = (path.to_owned(), stamp, points);
        if let Some(kept) = lock(&self.kept).overviews.get(&key) {
            return Some(kept.clone());
        }
        let waveform = db.waveform(Path::new(path), stamp).ok().flatten()?;
        let made: Arc<[u8]> = overview(&waveform, points).into();
        let mut kept = lock(&self.kept);
        if kept.overviews.insert(key.clone(), made.clone()).is_none() {
            kept.order.push_back(key);
            if kept.order.len() > self.capacity {
                if let Some(oldest) = kept.order.pop_front() {
                    kept.overviews.remove(&oldest);
                }
            }
        }
        Some(made)
    }
}

/// `w` in `points` points of four bytes, the height of the envelope then the red, green and blue,
/// as the deck draws its slices (`dto::waveform_bytes`): each point takes the colour of the
/// loudest slice it covers and the mean height of them, stretched so that the loudest point of
/// the track reaches the top (a peak per point would fill every row of a long track alike).
pub fn overview(w: &Waveform, points: usize) -> Vec<u8> {
    let heights = envelope::heights(w);
    let covered = |point: usize| {
        let from = point * heights.len() / points;
        let to = ((point + 1) * heights.len() / points).max(from + 1).min(heights.len());
        from..to
    };
    let means: Vec<u32> = (0..points)
        .map(|point| {
            let slices = covered(point);
            let count = slices.len().max(1) as u32;
            slices.map(|slice| u32::from(heights[slice])).sum::<u32>() / count
        })
        .collect();
    let top = means.iter().copied().max().unwrap_or(0).max(1);
    let mut bytes = Vec::with_capacity(points * 4);
    for (point, mean) in means.into_iter().enumerate() {
        match covered(point).max_by_key(|&slice| heights[slice]) {
            Some(slice) => {
                bytes.push((mean * 255 / top) as u8);
                bytes.extend(envelope::colour(w, slice));
            }
            None => bytes.extend([0; 4]),
        }
    }
    bytes
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `len` slices of a steady `[low, mid, high]`, with the `spikes` of other bands set in.
    fn waveform(len: usize, spikes: &[(usize, [u8; 3])]) -> Waveform {
        let mut w = Waveform::new(150);
        for slice in 0..len {
            let [low, mid, high] = spikes.iter().find(|s| s.0 == slice).map_or([10; 3], |s| s.1);
            w.peak.push(low.max(mid).max(high));
            w.low.push(low);
            w.mid.push(mid);
            w.high.push(high);
        }
        w
    }

    #[test]
    fn a_point_takes_the_colour_of_the_loudest_slice_it_covers() {
        let w = waveform(60, &[(15, [0, 0, 250]), (45, [0, 200, 0])]);
        let bytes = overview(&w, 2);
        assert_eq!(bytes[1..4], [0, 0, 255], "the high band lights the blue");
        assert_eq!(bytes[5..8], [0, 230, 0], "the mid band, the green");
    }

    #[test]
    fn the_loudest_point_reaches_the_top_and_a_quiet_stretch_stays_low() {
        let spikes: Vec<(usize, [u8; 3])> = (0..30).map(|slice| (slice, [200, 0, 0])).collect();
        let w = waveform(60, &spikes);
        let heights: Vec<u8> = overview(&w, 2).chunks(4).map(|p| p[0]).collect();
        assert_eq!(heights[0], 255);
        assert!(heights[1] < 100, "the second half is quiet: {heights:?}");
    }

    #[test]
    fn a_track_shorter_than_its_points_repeats_its_slices() {
        let w = waveform(2, &[(0, [200, 0, 0]), (1, [0, 0, 200])]);
        let points: Vec<Vec<u8>> = overview(&w, 4).chunks(4).map(<[u8]>::to_vec).collect();
        assert_eq!(points[0], points[1]);
        assert_eq!(points[2], points[3]);
        assert_ne!(points[0], points[2]);
    }

    fn track(db: &LibraryDb, dir: &Path, name: &str, w: Option<&Waveform>) -> String {
        let path = dir.join(name);
        std::fs::write(&path, name).unwrap();
        if let Some(w) = w {
            db.save_waveform(&path, FileStamp::of(&path).unwrap(), w).unwrap();
        }
        path.display().to_string()
    }

    #[test]
    fn each_track_is_a_byte_then_its_points() {
        let dir = std::env::temp_dir().join(format!("prisme-overviews-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let db = LibraryDb::open_in_memory().unwrap();
        let w = waveform(30, &[(5, [250, 0, 0]), (20, [0, 0, 200])]);
        let known = track(&db, &dir, "known.mp3", Some(&w));
        let unanalysed = track(&db, &dir, "unanalysed.mp3", None);
        let missing = dir.join("missing.mp3").display().to_string();

        let overviews = Overviews::default();
        let paths = [known, unanalysed, missing];
        let bytes = overviews.read(&db, &paths, 3);
        let again = overviews.read(&db, &paths, 3);
        std::fs::remove_dir_all(&dir).unwrap();

        let size = 1 + 3 * 4;
        assert_eq!(bytes.len(), 3 * size);
        assert_eq!(bytes[0], 1);
        assert_eq!(bytes[1..size], overview(&w, 3));
        assert_eq!(bytes[size..], vec![0; 2 * size]);
        assert_eq!(again, bytes, "kept");
    }

    #[test]
    fn the_points_and_the_paths_are_capped() {
        let db = LibraryDb::open_in_memory().unwrap();
        let paths = vec![String::from("nowhere.mp3"); MAX_PATHS + 10];
        let overviews = Overviews::default();
        assert_eq!(overviews.read(&db, &paths, 100_000).len(), MAX_PATHS * (1 + MAX_POINTS * 4));
        assert_eq!(overviews.read(&db, &paths[..1], 0).len(), 1 + 4, "at least one point");
    }

    #[test]
    fn a_track_changed_has_its_overview_made_again() {
        let dir = std::env::temp_dir().join(format!("prisme-overviews-changed-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let db = LibraryDb::open_in_memory().unwrap();
        let overviews = Overviews::default();
        let path = track(&db, &dir, "a.mp3", Some(&waveform(30, &[(5, [250, 0, 0])])));
        let before = overviews.read(&db, std::slice::from_ref(&path), 2);
        std::fs::write(&path, "longer than before").unwrap();
        let stamp = FileStamp::of(Path::new(&path)).unwrap();
        db.save_waveform(Path::new(&path), stamp, &waveform(30, &[(25, [0, 0, 250])])).unwrap();
        let after = overviews.read(&db, std::slice::from_ref(&path), 2);
        std::fs::remove_dir_all(&dir).unwrap();
        assert_ne!(before, after);
    }

    #[test]
    fn the_oldest_overviews_are_forgotten() {
        let dir = std::env::temp_dir().join(format!("prisme-overviews-old-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let db = LibraryDb::open_in_memory().unwrap();
        let w = waveform(30, &[(5, [250, 0, 0])]);
        let paths: Vec<String> = (0..3).map(|i| track(&db, &dir, &format!("{i}.mp3"), Some(&w))).collect();
        let overviews = Overviews::holding(2);
        overviews.read(&db, &paths, 2);
        std::fs::remove_dir_all(&dir).unwrap();
        let kept = lock(&overviews.kept);
        assert_eq!(kept.overviews.len(), 2);
        assert_eq!(kept.order.iter().map(|k| k.0.as_str()).collect::<Vec<_>>(), [&paths[1], &paths[2]]);
    }
}

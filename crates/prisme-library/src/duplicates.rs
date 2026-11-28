//! Duplicates: tracks that are the same song, by their artist and title tags (or file
//! name when they have none), ignoring case, accents aside, spaces and punctuation.

use crate::db::TrackRecord;
use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::path::Path;

/// The files that keep all of the sound.
const LOSSLESS: [&str; 6] = ["flac", "wav", "aif", "aiff", "wv", "ape"];

/// Groups of two or more tracks that look like the same song, in a stable order.
pub fn duplicate_groups<'r>(records: impl IntoIterator<Item = &'r TrackRecord>) -> Vec<Vec<&'r TrackRecord>> {
    let mut groups: BTreeMap<String, Vec<&TrackRecord>> = BTreeMap::new();
    for record in records {
        if let Some(key) = song_key(record) {
            groups.entry(key).or_default().push(record);
        }
    }
    groups.into_values().filter(|g| g.len() > 1).collect()
}

/// Which of two tracks of a song is kept in view when its duplicates are hidden, the greater:
/// the one the DJ did the most with (cues, rating, plays, corrections, colour), else the better
/// file (lossless, then the more bytes a second), else the first by path.
pub fn keep_order(a: &TrackRecord, b: &TrackRecord) -> Ordering {
    let set = |r: &TrackRecord| {
        (r.cue_count, r.marks.rating, r.play_count, !r.edits.is_empty(), r.marks.color.is_some())
    };
    let lossless = |r: &TrackRecord| {
        let extension = Path::new(&r.path).extension().map(|e| e.to_string_lossy().to_lowercase());
        extension.is_some_and(|e| LOSSLESS.contains(&e.as_str()))
    };
    let rate =
        |r: &TrackRecord| r.duration_s.filter(|&d| d > 0.0).map_or(0.0, |d| r.version.stamp.size as f64 / d);
    set(a)
        .cmp(&set(b))
        .then(lossless(a).cmp(&lossless(b)))
        .then(rate(a).total_cmp(&rate(b)))
        .then(b.path.cmp(&a.path))
}

/// What tells a song apart from the others, whatever its file: two tracks with the same are
/// duplicates.
pub(crate) fn song_key(record: &TrackRecord) -> Option<String> {
    let tags = &record.tags;
    let text = match (&tags.artist, &tags.title) {
        (Some(artist), Some(title)) => format!("{artist} {title}"),
        _ => Path::new(&record.path).file_stem()?.to_string_lossy().into_owned(),
    };
    let key: String = text.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect();
    (!key.is_empty()).then_some(key)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::FileStamp;
    use prisme_analysis::TrackAnalysis;
    use prisme_media::TrackTags;

    fn record(path: &str, artist: Option<&str>, title: Option<&str>) -> TrackRecord {
        let tags = TrackTags {
            artist: artist.map(Into::into),
            title: title.map(Into::into),
            ..TrackTags::default()
        };
        let analysis = TrackAnalysis::default();
        TrackRecord::analyzed(Path::new(path), FileStamp { size: 1, modified_ms: 1 }, 1.0, analysis, tags)
    }

    #[test]
    fn same_song_by_tags_or_file_name() {
        let records = [
            record("C:/a/strobe.mp3", Some("deadmau5"), Some("Strobe")),
            record("C:/b/Strobe (copy).flac", Some("Deadmau5"), Some("strobe!")),
            record("C:/c/other.mp3", Some("deadmau5"), Some("Ghosts n Stuff")),
            record("C:/d/Untagged Song.mp3", None, None),
            record("C:/e/untagged_song.wav", None, None),
        ];
        let groups = duplicate_groups(&records);
        let paths: Vec<Vec<&str>> =
            groups.iter().map(|g| g.iter().map(|r| r.path.as_str()).collect()).collect();
        assert_eq!(
            paths,
            [
                vec!["C:/a/strobe.mp3", "C:/b/Strobe (copy).flac"],
                vec!["C:/d/Untagged Song.mp3", "C:/e/untagged_song.wav"]
            ]
        );
    }

    #[test]
    fn the_track_kept_of_a_song_is_the_one_set_else_the_better_file() {
        let mut mp3 = record("C:/a/strobe.mp3", Some("deadmau5"), Some("Strobe"));
        let mut flac = record("C:/b/strobe.flac", Some("deadmau5"), Some("Strobe"));
        let kept = |a: &TrackRecord, b: &TrackRecord| {
            if keep_order(a, b).is_ge() {
                a.path.clone()
            } else {
                b.path.clone()
            }
        };
        assert_eq!(kept(&mp3, &flac), "C:/b/strobe.flac", "lossless");
        mp3.version.stamp.size = 9_000_000;
        assert_eq!(kept(&mp3, &flac), "C:/b/strobe.flac", "lossless before the bytes");
        flac.path = "C:/b/strobe.mp3".into();
        assert_eq!(kept(&mp3, &flac), "C:/a/strobe.mp3", "the more bytes a second");
        flac.marks.rating = 3;
        assert_eq!(kept(&mp3, &flac), "C:/b/strobe.mp3", "rated");
        mp3.cue_count = 1;
        assert_eq!(kept(&mp3, &flac), "C:/a/strobe.mp3", "its cues first");
    }
}

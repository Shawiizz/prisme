//! The tags and cover art Prisme reads from each format.

mod common;

use common::{fixture, set_genre};
use prisme_media::read_tags;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

struct Scratch(PathBuf);

impl Scratch {
    fn of(name: &str) -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let copy = std::env::temp_dir().join(format!("prisme-tags-{}-{n}-{name}", std::process::id()));
        std::fs::copy(fixture(name), &copy).unwrap();
        Self(copy)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

#[test]
fn the_genre_is_read_from_each_format() {
    for name in ["silence.mp3", "silence.flac", "silence.ogg", "silence.m4a"] {
        let file = Scratch::of(name);
        set_genre(&file.0, "Deep House");
        let (tags, cover) = read_tags(&file.0).unwrap();
        assert_eq!(tags.genre.as_deref(), Some("Deep House"), "{name}");
        assert!(cover.is_none(), "{name}");
    }
}

#[test]
fn a_file_with_no_tag_has_empty_tags() {
    let file = Scratch::of("silence.flac");
    let (tags, _) = read_tags(&file.0).unwrap();
    assert!(tags.genre.is_none());
}

#[test]
fn a_file_that_is_not_audio_has_no_tags_to_read() {
    let file = std::env::temp_dir().join(format!("prisme-tags-{}-notes.mp3", std::process::id()));
    std::fs::write(&file, "not audio at all").unwrap();
    assert!(read_tags(&file).is_err());
    std::fs::remove_file(file).unwrap();
}

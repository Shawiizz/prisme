use lofty::config::WriteOptions;
use lofty::file::TaggedFileExt;
use lofty::prelude::Accessor;
use lofty::tag::{Tag, TagExt};
use std::path::{Path, PathBuf};

pub fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name)
}

/// What another program does to a file: `genre` written into its primary tag.
pub fn set_genre(path: &Path, genre: &str) {
    let mut file = lofty::read_from_path(path).unwrap();
    if file.primary_tag().is_none() {
        let kind = file.primary_tag_type();
        file.insert_tag(Tag::new(kind));
    }
    let tag = file.primary_tag_mut().unwrap();
    tag.set_genre(genre.to_owned());
    tag.save_to_path(path, WriteOptions::default()).unwrap();
}

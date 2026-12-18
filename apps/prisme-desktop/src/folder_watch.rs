//! Watches the music folders. When audio files or folders appear, change or go, the new and
//! changed files are analysed, the folder shown, if it is one of those changed, is listed again,
//! and the interface is told which changed (`folders-changed`), for its tree of folders.

use crate::library_service::LibraryService;
use crate::state::AppState;
use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::Arc;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};

/// Changes are handled once the folder has been quiet this long: copying an album is a
/// burst of events.
const SETTLE: Duration = Duration::from_millis(1500);

/// Tells the interface the folders whose listing changed.
pub const FOLDERS_CHANGED_EVENT: &str = "folders-changed";

/// Watches while it is alive.
pub struct FolderWatch {
    watcher: RecommendedWatcher,
}

impl FolderWatch {
    /// A watch of no folder yet (see [`FolderWatch::add`]).
    pub fn start(app: AppHandle, library: Arc<LibraryService>) -> notify::Result<Self> {
        let (events, received) = mpsc::channel();
        let watcher = notify::recommended_watcher(events)?;
        std::thread::Builder::new()
            .name("prisme-folder-watch".into())
            .spawn(move || {
                while let Ok(first) = received.recv() {
                    let mut changes = Changes::default();
                    changes.add(first);
                    loop {
                        match received.recv_timeout(SETTLE) {
                            Ok(event) => changes.add(event),
                            Err(RecvTimeoutError::Timeout) => break,
                            Err(RecvTimeoutError::Disconnected) => return,
                        }
                    }
                    let mut folders = changes.folders();
                    folders.retain(|folder| !library.is_excluded(folder));
                    if folders.is_empty() {
                        continue;
                    }
                    library.start();
                    let folders: Vec<PathBuf> = folders.into_iter().collect();
                    crate::actions::browse::files_changed(&app.state::<AppState>(), &library.db, &folders);
                    let paths: Vec<String> = folders.iter().map(|f| f.display().to_string()).collect();
                    let _ = app.emit(FOLDERS_CHANGED_EVENT, paths);
                }
            })
            .expect("cannot start the folder watch thread");
        Ok(Self { watcher })
    }

    /// Watches the music folder `root` too, and everything under it.
    pub fn add(&mut self, root: &Path) -> notify::Result<()> {
        self.watcher.watch(root, RecursiveMode::Recursive)
    }
}

/// What a burst of events changed.
#[derive(Default)]
struct Changes {
    /// Folders whose listing changed: audio files or sub-folders came or went.
    folders: BTreeSet<PathBuf>,
}

impl Changes {
    fn add(&mut self, event: notify::Result<Event>) {
        let Ok(event) = event else { return };
        if matches!(event.kind, EventKind::Access(_)) {
            return;
        }
        // hidden entries are not music
        let visible =
            |path: &Path| !path.components().any(|c| c.as_os_str().to_string_lossy().starts_with('.'));
        for path in event.paths.into_iter().filter(|p| visible(p)) {
            // a removed path cannot be checked: one without extension counts as a folder
            let listed = prisme_media::is_supported(&path) || path.extension().is_none() || path.is_dir();
            if let Some(parent) = path.parent().filter(|_| listed) {
                self.folders.insert(parent.to_path_buf());
            }
        }
    }

    /// The folders to look at again.
    fn folders(self) -> BTreeSet<PathBuf> {
        self.folders
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use notify::event::{AccessKind, CreateKind, RemoveKind};

    fn event(kind: EventKind, paths: &[&str]) -> notify::Result<Event> {
        Ok(paths.iter().fold(Event::new(kind), |e, p| e.add_path(PathBuf::from(p))))
    }

    #[test]
    fn only_listed_paths_count() {
        let mut changes = Changes::default();
        changes.add(event(EventKind::Create(CreateKind::File), &["C:/Music/House/new.mp3"]));
        changes.add(event(EventKind::Create(CreateKind::File), &["C:/Music/House/set.csv"]));
        changes.add(event(EventKind::Remove(RemoveKind::Any), &["C:/Music/Old Folder"]));
        changes.add(event(EventKind::Access(AccessKind::Any), &["C:/Music/Techno/a.flac"]));
        changes.add(event(EventKind::Create(CreateKind::File), &["C:/Music/Techno/.hidden/a.flac"]));
        assert_eq!(
            changes.folders().into_iter().collect::<Vec<_>>(),
            [PathBuf::from("C:/Music"), PathBuf::from("C:/Music/House")]
        );
    }
}

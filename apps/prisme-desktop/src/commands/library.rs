//! The library as the interface browses it: each gesture a command, done in its turn among the
//! actions on the library's lane, what came of it told on the channel it gives (`reply`); the list shown comes back with the status
//! stream, the window of rows a scroll asks for at once (`library_viewport`).

use crate::actions::browse::{self, effective, Library};
use crate::actions::Actions;
use crate::commands::{blocking, replying, Outcome};
use crate::dto::{LibraryMenuDto, LibraryViewDto, LibraryWindowDto, NamedTrackDto, SeparateDto, SourceDto};
use crate::error::AppResult;
use crate::library_service::LibraryService;
use crate::overviews::Overviews;
use crate::state::{lock, AppState};
use crate::stems_service::StemsService;
use prisme_actions::lane::Lane;
use prisme_library::browse::{Column, Pick, Scope};
use prisme_library::{within, LibraryDb};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tauri::ipc::{Channel, Response};
use tauri::{AppHandle, Manager, State};

/// Most tracks the command palette is given for a search.
const SEARCH_LIMIT: usize = 500;

/// Does `act` on the library in its turn among the actions, on the library's lane, `reply`
/// hearing what came of it: a list opened may read a folder, which the actions of the decks sent
/// after it do not wait for, and a load does (see `prisme_actions::lane`).
pub(crate) fn in_turn<R: Serialize + Send + 'static>(
    app: &AppHandle,
    reply: Channel<Outcome<R>>,
    act: impl FnOnce(&AppState, &LibraryDb) -> AppResult<R> + Send + 'static,
) {
    let (doing, reply) = (app.clone(), replying(reply));
    app.state::<Actions>().in_turn_on(Lane::Library, move || {
        let (state, library) = (doing.state::<AppState>(), doing.state::<Arc<LibraryService>>());
        reply.send(act(&state, &library.db));
    });
}

/// Looks for new or changed files in the music folder and analyses them, shown as a rescan
/// (see `FoldersStateDto::rescanning`). Off the main thread: the analysis running stops first.
#[tauri::command]
pub async fn rescan_library(app: AppHandle) -> AppResult<()> {
    blocking(move || {
        app.state::<Arc<LibraryService>>().rescan();
        Ok(())
    })
    .await
}

/// Pauses the analysis of the music folders (the file being analysed ends, no other starts), or
/// resumes it. A deck playing may still hold it back (see `FoldersStateDto::progress`).
#[tauri::command]
pub async fn set_analysis_paused(app: AppHandle, paused: bool) -> AppResult<()> {
    app.state::<Arc<LibraryService>>().pause(paused);
    Ok(())
}

/// Shows `source`: the whole list, in its own order if it has one.
#[tauri::command]
pub async fn library_open(app: AppHandle, source: SourceDto, reply: Channel<Outcome<()>>) {
    in_turn(&app, reply, move |state, db| browse::open(state, db, source.into()))
}

/// Shows the folder above the one shown, inside its music folder.
#[tauri::command]
pub async fn library_up(app: AppHandle, reply: Channel<Outcome<()>>) {
    in_turn(&app, reply, browse::up)
}

/// Searches the list shown (or the whole library) for every word of `text`: the list as it is
/// then, at once.
#[tauri::command]
pub async fn library_filter(app: AppHandle, text: String, reply: Channel<Outcome<LibraryViewDto>>) {
    in_turn(&app, reply, move |state, _| {
        state.browse(|l| l.browser.set_filter(&text));
        Ok(browse::shown(state, Library::view))
    })
}

/// Searches the list browsed, or the whole library.
#[tauri::command]
pub async fn library_scope(app: AppHandle, scope: Scope, reply: Channel<Outcome<()>>) {
    in_turn(&app, reply, move |state, _| {
        state.browse(|l| l.browser.set_scope(scope));
        Ok(())
    })
}

/// Sorts the rows by `column`, the other way if they already are; by how well they follow the
/// deck they are compared with as it sounds now.
#[tauri::command]
pub async fn library_sort(app: AppHandle, column: Column, reply: Channel<Outcome<()>>) {
    let view = app.state::<Actions>().view(&app);
    in_turn(&app, reply, move |state, _| {
        let mix = (column == Column::Mix).then(|| {
            let deck = effective(lock(&state.library).browser.reference(), view.decks_in_use);
            let path = lock(&state.tracks)[deck].as_ref().map(|t| t.path.clone());
            browse::mix_reference(&view, deck, path.as_deref())
        });
        state.browse(|l| l.browser.sort_by(column, mix));
        Ok(())
    })
}

/// Picks the row of the track at `path` (played at `played_at_ms`, in a set) as `pick` says.
#[tauri::command]
pub async fn library_select(
    app: AppHandle,
    path: String,
    played_at_ms: Option<i64>,
    pick: Pick,
    reply: Channel<Outcome<()>>,
) {
    in_turn(&app, reply, move |state, _| {
        browse::select(state, &path, played_at_ms, pick);
        Ok(())
    })
}

/// Picks the rows shown from `from` to `to`, a frame drawn over them: the cursor on `to`.
#[tauri::command]
pub async fn library_select_span(app: AppHandle, from: usize, to: usize, reply: Channel<Outcome<()>>) {
    in_turn(&app, reply, move |state, _| {
        browse::select_span(state, from, to);
        Ok(())
    })
}

/// Compares the tracks with deck `deck`: the keys that mix with it, the pitch to its tempo.
#[tauri::command]
pub async fn library_compare_with(app: AppHandle, deck: usize, reply: Channel<Outcome<()>>) {
    in_turn(&app, reply, move |state, _| {
        state.browse(|l| l.browser.compare_with(deck));
        Ok(())
    })
}

/// The rows the interface shows, `count` from the `first`, asked at `asked` on its clock (ms):
/// at once, and again with the status stream as they change; the window asked last whatever
/// order the calls come in. Off the main thread: a track shown first is looked for its stems.
#[tauri::command(async)]
pub fn library_viewport(
    state: State<'_, AppState>,
    first: usize,
    count: usize,
    asked: f64,
) -> LibraryWindowDto {
    lock(&state.library).ask_window(first, count, asked);
    browse::shown(&state, Library::window)
}

/// The rows on the screen, `count` from the `first`, once it followed the cursor to where it was
/// after `cursor_moves`: a knob goes on from what the DJ sees.
#[tauri::command(async)]
pub fn library_sight(state: State<'_, AppState>, first: usize, count: usize, cursor_moves: u64) {
    lock(&state.library).browser.set_sight(first, count, cursor_moves);
}

/// What the menu of the tracks at `paths` (else of those selected) can do with them.
#[tauri::command]
pub async fn library_menu(
    app: AppHandle,
    paths: Option<Vec<String>>,
    reply: Channel<Outcome<LibraryMenuDto>>,
) {
    let stems = app.clone();
    in_turn(&app, reply, move |state, _| Ok(menu(state, &stems.state::<StemsService>(), paths)))
}

fn menu(state: &AppState, stems: &StemsService, paths: Option<Vec<String>>) -> LibraryMenuDto {
    let paths = browse::tracks(state, paths);
    let library = lock(&state.library);
    let browser = &library.browser;
    let catalogue = browser.catalogue();
    let tracks: Vec<_> = paths.iter().filter_map(|p| catalogue.find(p)).map(|id| catalogue.get(id)).collect();
    let elsewhere = browser.elsewhere_among(&paths).len();
    let folders: Vec<&Path> = paths.iter().filter_map(|p| Path::new(p).parent()).collect();
    let shared = folders.first().filter(|first| folders.iter().all(|f| f == *first)).copied();
    let folder = shared.filter(|_| elsewhere == paths.len() && elsewhere > 0);
    let holds = folder.and_then(|folder| browser.roots().iter().find(|root| within(root, folder)));
    let genres: Vec<&str> = tracks
        .iter()
        .map(|t| t.record.as_ref().and_then(|r| r.tags.genre.as_deref()).unwrap_or(""))
        .collect();
    let genre = match genres.first() {
        Some(genre) if genres.iter().all(|g| g == genre) && !genre.is_empty() => genre.to_string(),
        _ => shared
            .and_then(Path::file_name)
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default(),
    };
    let readable: Vec<PathBuf> =
        tracks.iter().filter(|t| t.analysed()).map(|t| PathBuf::from(&t.path)).collect();
    LibraryMenuDto {
        count: paths.len(),
        first: tracks.first().map(|t| NamedTrackDto::of(t)),
        removable: browser.removable().then(|| SourceDto::from(browser.source())),
        elsewhere,
        folder: folder.map(|f| f.display().to_string()),
        holds: holds.map(|root| root.display().to_string()),
        genre,
        separable: stems.separable(readable).len(),
    }
}

/// Separates those of the tracks at `paths` (else of those selected) the installed models have
/// stems to add to, analysed and not queued already; without a model, offers the models for
/// those analysed.
#[tauri::command]
pub async fn separate_tracks(
    app: AppHandle,
    paths: Option<Vec<String>>,
    reply: Channel<Outcome<SeparateDto>>,
) {
    let stems = app.clone();
    in_turn(&app, reply, move |state, _| {
        let paths = browse::tracks(state, paths);
        let readable = {
            let library = lock(&state.library);
            let catalogue = library.browser.catalogue();
            let analysed =
                |path: &&String| catalogue.find(path).is_some_and(|id| catalogue.get(id).analysed());
            paths.iter().filter(analysed).map(PathBuf::from).collect()
        };
        let stems = stems.state::<StemsService>();
        stems.separate(stems.separable(readable))
    })
}

/// Takes the tracks at `paths` (else those selected) out of the list shown, the prepare list or
/// a crate filled by hand.
#[tauri::command]
pub async fn remove_from_list(app: AppHandle, paths: Option<Vec<String>>, reply: Channel<Outcome<()>>) {
    in_turn(&app, reply, move |state, db| browse::remove_from_list(state, db, paths))
}

/// Takes the tracks from elsewhere among `paths` (else among those selected) out of the
/// library, their files left as they are: their cues, corrections and crate entries are kept
/// for when the same audio comes back.
#[tauri::command]
pub async fn remove_from_library(app: AppHandle, paths: Option<Vec<String>>, reply: Channel<Outcome<()>>) {
    in_turn(&app, reply, move |state, db| browse::remove_from_library(state, db, paths))
}

/// Tracks of the whole library a search for `query` finds, by the rule of the lists' searches:
/// the command palette's.
#[tauri::command(async)]
pub fn search_library(state: State<'_, AppState>, query: String) -> Vec<NamedTrackDto> {
    lock(&state.library).browser.search(&query, SEARCH_LIMIT).into_iter().map(NamedTrackDto::of).collect()
}

/// The genres of the library, the most common first (suggestions when tagging).
#[tauri::command(async)]
pub fn library_genres(library: State<'_, Arc<LibraryService>>) -> AppResult<Vec<String>> {
    Ok(library.db.genres()?)
}

/// The overviews of the tracks `paths`, each of `points` points, in binary (`Overviews::read`):
/// for each track in order, a byte (1 if its waveform is known, else 0) then four bytes for
/// each point, the height of the envelope, then the red, green and blue.
#[tauri::command]
pub async fn track_overviews(app: AppHandle, paths: Vec<String>, points: usize) -> AppResult<Response> {
    let bytes = blocking(move || {
        Ok(app.state::<Overviews>().read(&app.state::<Arc<LibraryService>>().db, &paths, points))
    });
    bytes.await.map(Response::new)
}

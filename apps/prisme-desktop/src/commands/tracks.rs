use crate::dto::SeparationDto;
use crate::state::AppState;
use prisme_engine::Stem;
use prisme_media::TrackAudio;
use std::sync::Arc;
use tauri::ipc::{Channel, Response};
use tauri::State;

/// Sends the waveform of the track on `deck` to `channel` (`dto::waveform_bytes`): what is
/// known of it at once, then, while the track is decoded, what changed of it as it grows. Nothing
/// once another track was loaded.
#[tauri::command]
pub fn watch_waveform(state: State<'_, AppState>, deck: usize, load_id: u64, channel: Channel) {
    if let Some(waveform) = state.with_loaded(deck, load_id, |t| t.waveform.same()) {
        waveform.watch(channel);
    }
}

/// The track on `deck` and its stems once it is all separated: the stems of what the DJ plays
/// (the vocals alone, or all of them), `None` while some are missing or after another load.
fn separated(state: &AppState, deck: usize, load_id: u64) -> Option<(Arc<TrackAudio>, Vec<Arc<TrackAudio>>)> {
    state
        .with_loaded(deck, load_id, |t| {
            let stems: &[Stem] = match SeparationDto::of(|s| t.stems[s as usize].is_some()) {
                SeparationDto::None => return None,
                SeparationDto::Vocals => &[Stem::Vocals],
                SeparationDto::Full => &Stem::ALL,
            };
            let stems: Option<Vec<_>> = stems.iter().map(|&s| t.stems[s as usize].clone()).collect();
            Some((t.audio.clone(), stems?))
        })
        .flatten()
}

/// The number of parts, then the rows of a part each, one after the other; empty without rows.
fn rows_bytes(rows: Option<Vec<Vec<u8>>>) -> Response {
    let bytes: Vec<u8> = rows
        .map(|rows| std::iter::once(rows.len() as u8).chain(rows.into_iter().flatten()).collect())
        .unwrap_or_default();
    Response::new(bytes)
}

/// Where each part of the separated track on `deck` plays (`prisme_analysis::stem_activity`), as
/// its lane shows it (`stem_activity::shown`): the number of parts, then a row for the vocals
/// and the instrumental, or for the vocals, drums, bass and other instruments, one after the
/// other; empty until the track is all separated.
#[tauri::command(async)]
pub fn stem_activity(state: State<'_, AppState>, deck: usize, load_id: u64) -> Response {
    let rows = separated(&state, deck, load_id).and_then(|(audio, stems)| {
        prisme_analysis::stem_activity(&audio, &stems.iter().map(|s| &**s).collect::<Vec<_>>())
    });
    rows_bytes(rows.map(|rows| {
        rows.into_iter()
            .map(|row| row.into_iter().map(prisme_analysis::stem_activity::shown).collect())
            .collect()
    }))
}

/// The waveform of each part of the separated track on `deck` (`prisme_analysis::stem_waveform`),
/// in the parts and the order of [`stem_activity`]; empty until the track is all separated.
#[tauri::command(async)]
pub fn stem_waveform(state: State<'_, AppState>, deck: usize, load_id: u64) -> Response {
    let rows = separated(&state, deck, load_id).and_then(|(audio, stems)| {
        prisme_analysis::stem_waveform(&audio, &stems.iter().map(|s| &**s).collect::<Vec<_>>())
    });
    rows_bytes(rows)
}

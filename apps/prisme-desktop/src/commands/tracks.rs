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

/// The track on `deck` and the stems it has so far, being separated or not (the stems of what
/// the DJ plays: the vocals alone, or all of them), `None` without any, or after another load.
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

/// The slices per second of what is asked: the waveform's (`fine`), or the lanes'.
fn slices_per_s(fine: bool) -> f64 {
    if fine {
        f64::from(prisme_analysis::waveform::WAVEFORM_SLICES_PER_S)
    } else {
        prisme_analysis::ACTIVITY_SLICES_PER_S
    }
}

/// The stretches of the separated track on `deck` that every stem is separated over, as slices
/// (`fine`: the waveform's, else the lanes'): the number of parts, the slices of the whole
/// track, then the start and the end of each stretch, in order, as little-endian words; empty
/// without stems.
#[tauri::command(async)]
pub fn stem_cover(state: State<'_, AppState>, deck: usize, load_id: u64, fine: bool) -> Response {
    let bytes: Vec<u8> = separated(&state, deck, load_id)
        .map(|(audio, stems)| {
            let stems: Vec<&TrackAudio> = stems.iter().map(|s| &**s).collect();
            let per_s = slices_per_s(fine);
            let words = std::iter::once(prisme_analysis::slice_count(&audio, per_s) as u32)
                .chain(
                    prisme_analysis::covered_slices(&audio, &stems, per_s)
                        .into_iter()
                        .flat_map(|r| [r.start as u32, r.end as u32]),
                )
                .flat_map(u32::to_le_bytes);
            std::iter::once(stems.len() as u8 + 1).chain(words).collect()
        })
        .unwrap_or_default();
    Response::new(bytes)
}

/// Where each part of the separated track on `deck` plays over the `slices` (`fine`: its
/// waveform at `prisme_analysis::stem_waveform`, else as its lane shows it,
/// `stem_activity::shown`), in the parts and the order of [`stem_cover`]: a row of bytes per
/// part, one after the other; empty unless the slices are separated.
#[tauri::command(async)]
pub fn stem_rows(
    state: State<'_, AppState>,
    deck: usize,
    load_id: u64,
    fine: bool,
    from: usize,
    to: usize,
) -> Response {
    let bytes: Vec<u8> = separated(&state, deck, load_id)
        .and_then(|(audio, stems)| {
            let stems: Vec<&TrackAudio> = stems.iter().map(|s| &**s).collect();
            if fine {
                prisme_analysis::stem_waveform(&audio, &stems, from..to)
            } else {
                prisme_analysis::stem_activity(&audio, &stems, from..to).map(|rows| {
                    let lane =
                        |row: Vec<u8>| row.into_iter().map(prisme_analysis::stem_activity::shown).collect();
                    rows.into_iter().map(lane).collect()
                })
            }
        })
        .map(|rows| rows.into_iter().flatten().collect())
        .unwrap_or_default();
    Response::new(bytes)
}

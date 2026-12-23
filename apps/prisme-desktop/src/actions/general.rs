//! What the DJ sets for every deck (quantize, the waveforms' zoom), and the recording of the
//! mix (see `recording`).

use super::Performing;
use crate::dto::{RecordInputsDto, RecordOptionDto, RecordingDto};
use crate::error::{AppError, AppResult};
use crate::library_service::LibraryService;
use crate::preferences::UiPreferences;
use crate::recording::Recorder;
use crate::state::{lock, AppState};
use prisme_engine::{Command, RecordSource};
use prisme_library::LibraryDb;
use std::sync::Arc;
use tauri::{AppHandle, Manager};

/// Where recordings go, in the documents: out of the music folder, so that they do not end up
/// in the library.
const FOLDER: &str = "Prisme Recordings";

/// Loops, jumps, cues and samples on the beat, or not; kept for the next start.
pub fn set_quantize(state: &AppState, enabled: bool) -> AppResult<()> {
    state.update_preferences(|p| p.dj.quantize = enabled);
    state.send_if_running(Command::SetQuantize { enabled })
}

/// The scrolling waveforms zoomed in `steps` (out below zero), or back to their own (`None`);
/// kept for the next start.
pub fn zoom_waveforms(state: &AppState, steps: Option<i8>) {
    let (out, inn) = UiPreferences::WAVEFORM_ZOOMS.into_inner();
    state.update_settings(|p| {
        p.ui.waveform_zoom =
            steps.map_or(0, |steps| p.ui.waveform_zoom.saturating_add(steps).clamp(out, inn));
    });
}

/// Starts recording `source`, never the master of a software mixer not in use (silence);
/// returns the file being written.
pub fn start_recording(
    app: &AppHandle,
    state: &AppState,
    db: Arc<LibraryDb>,
    source: RecordSource,
) -> AppResult<String> {
    let mut recorder = lock(&state.recorder);
    if recorder.is_some() {
        return Err(AppError::AlreadyRecording);
    }
    if source == RecordSource::Master && state.sample_rate().is_some() && !state.mixes_itself() {
        return Err(AppError::SilentMaster);
    }
    #[cfg(target_os = "android")]
    let documents = crate::folders::shared_documents();
    #[cfg(not(target_os = "android"))]
    let documents = app.path().document_dir().map_err(|e| AppError::Other(e.to_string()))?;
    let started = Recorder::start(app.clone(), state, source, &documents.join(FOLDER), db)?;
    let path = started.path().display().to_string();
    *recorder = Some(started);
    Ok(path)
}

/// Ends the recording, if one runs, and writes its tracklist next to it (the end of the
/// recording first): another stop waits until it is.
pub fn stop_recording(state: &AppState) -> Option<RecordingDto> {
    let mut recorder = lock(&state.recorder);
    recorder.take().map(|recorder| recorder.stop(state))
}

/// What can be recorded on the running audio: its master if the software mixer mixes, then each
/// pair of inputs of its devices, with the deck whose record comes in there.
pub fn record_options(state: &AppState) -> Vec<RecordOptionDto> {
    let session = lock(&state.session);
    let Some(session) = session.as_ref() else { return Vec::new() };
    let mixed = session.resolved.routing.any_mixed();
    let master = mixed.then_some(RecordOptionDto { source: RecordSource::Master, inputs: None });
    let several = session.plan.inputs.len() > 1;
    let read = session.resolved.deck_inputs;
    let pairs = session.plan.inputs.iter().zip(&session.format.inputs).flat_map(|(device, side)| {
        (0..side.channels.saturating_sub(1)).step_by(2).map(move |pair| {
            let first = side.offset + pair;
            RecordOptionDto {
                source: RecordSource::Input { first },
                inputs: Some(RecordInputsDto {
                    device: several.then(|| device.name.clone()),
                    first: pair,
                    deck: read.iter().position(|&input| input == Some(first)),
                }),
            }
        })
    });
    master.into_iter().chain(pairs).collect()
}

/// What a recording started without asking takes (from a controller, the command palette): the
/// inputs cabled to the recording, else the software mixer's master; none otherwise, rather than
/// inputs that may be silent or carry a record's timecode.
fn unasked_source(state: &AppState) -> Option<RecordSource> {
    let session = lock(&state.session);
    let resolved = &session.as_ref()?.resolved;
    match resolved.record {
        Some(first) => Some(RecordSource::Input { first }),
        None => resolved.routing.any_mixed().then_some(RecordSource::Master),
    }
}

impl Performing<'_> {
    /// The recording ended if one runs, else started (see [`unasked_source`]).
    pub(super) fn record(&self) -> AppResult<()> {
        if lock(&self.state.recorder).is_some() {
            stop_recording(self.state);
            return Ok(());
        }
        let source = unasked_source(self.state).ok_or(AppError::NoRecordSource)?;
        let Some(app) = self.app else { return Ok(()) };
        let Some(library) = app.try_state::<Arc<LibraryService>>() else { return Ok(()) };
        start_recording(app, self.state, library.db.clone(), source).map(drop)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::bench::Bench;
    use prisme_audio_io::Side;
    use prisme_engine::OutputRouting;
    use prisme_rig::{DeviceKey, Driver, Endpoint};

    /// The audio of `bench` comes in by `devices`, each with its channels.
    fn comes_in_by(bench: &Bench, devices: &[(&str, usize)]) {
        let mut session = lock(&bench.state.session);
        let session = session.as_mut().unwrap();
        let mut offset = 0;
        session.format.inputs.clear();
        session.plan.inputs.clear();
        for &(name, channels) in devices {
            session.format.inputs.push(Side { offset, channels });
            session.plan.inputs.push(Endpoint {
                device: DeviceKey::new(name),
                name: name.into(),
                driver: Driver {
                    backend: Default::default(),
                    output: None,
                    input: None,
                    outputs: 0,
                    inputs: channels as u16,
                    sample_rate: 48_000,
                    buffer_range: None,
                },
                buffer_frames: None,
                channels,
            });
            offset += channels;
        }
    }

    fn inputs(first: usize, device: Option<&str>, pair: usize, deck: Option<usize>) -> RecordOptionDto {
        RecordOptionDto {
            source: RecordSource::Input { first },
            inputs: Some(RecordInputsDto { device: device.map(Into::into), first: pair, deck }),
        }
    }

    #[test]
    fn the_master_is_offered_then_the_inputs_with_the_deck_that_reads_them() {
        let bench = Bench::new();
        comes_in_by(&bench, &[("Card", 6)]);
        let master = RecordOptionDto { source: RecordSource::Master, inputs: None };
        assert_eq!(
            record_options(&bench.state),
            [master, inputs(0, None, 0, Some(0)), inputs(2, None, 2, Some(1)), inputs(4, None, 4, None)]
        );
        bench.route(OutputRouting::external([Some(0), Some(2), None, None], Default::default()));
        assert_eq!(record_options(&bench.state).len(), 3, "no master with an external mixer");
    }

    #[test]
    fn the_inputs_of_several_devices_are_named_and_numbered_on_each() {
        let bench = Bench::new();
        comes_in_by(&bench, &[("Card", 4), ("USB microphone", 1), ("Mixer", 2)]);
        assert_eq!(
            record_options(&bench.state)[1..],
            [
                inputs(0, Some("Card"), 0, Some(0)),
                inputs(2, Some("Card"), 2, Some(1)),
                inputs(5, Some("Mixer"), 0, None)
            ]
        );
    }

    #[test]
    fn the_record_key_takes_the_inputs_cabled_to_it_else_the_master() {
        let bench = Bench::new();
        assert_eq!(unasked_source(&bench.state), Some(RecordSource::Master));
        lock(&bench.state.session).as_mut().unwrap().resolved.record = Some(4);
        assert_eq!(unasked_source(&bench.state), Some(RecordSource::Input { first: 4 }));
    }

    #[test]
    fn the_record_key_says_when_there_is_nothing_it_may_take() {
        let bench = Bench::new();
        bench.route(OutputRouting::external([Some(0), Some(2), None, None], Default::default()));
        assert!(matches!(bench.press("general.record", 1.0), Err(AppError::NoRecordSource)));
    }
}

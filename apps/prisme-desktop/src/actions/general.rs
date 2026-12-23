//! What the DJ sets for every deck (quantize, the waveforms' zoom), and the recording of the
//! mix (see `recording`).

use super::Performing;
use crate::dto::{RecordOptionDto, RecordingDto};
use crate::error::{AppError, AppResult};
use crate::library_service::LibraryService;
use crate::preferences::UiPreferences;
use crate::recording::Recorder;
use crate::state::{lock, AppState};
use prisme_engine::Command;
use prisme_engine::RecordSource;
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
/// returns the file being written. The source is kept: a recording started without asking
/// takes it again.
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
    state.update_preferences(|p| p.mixer.record_source = Some(source));
    Ok(path)
}

/// Ends the recording, if one runs, and writes its tracklist next to it (the end of the
/// recording first): another stop waits until it is.
pub fn stop_recording(state: &AppState) -> Option<RecordingDto> {
    let mut recorder = lock(&state.recorder);
    recorder.take().map(|recorder| recorder.stop(state))
}

/// What a recording started without asking takes (from a controller, the command palette):
/// the source recorded `last` if it is still offered and no turntable comes in there, else the
/// software mixer's master if it is offered; none otherwise, rather than inputs that may be
/// silent or carry a record's timecode.
fn preferred_source(options: &[RecordOptionDto], last: Option<RecordSource>) -> Option<RecordSource> {
    let kept = last.filter(|&last| options.iter().any(|o| o.source == last && !o.turntable));
    kept.or_else(|| options.iter().map(|o| o.source).find(|&s| s == RecordSource::Master))
}

/// What can be recorded on the running audio: its master if the software mixer mixes, then each
/// input pair, those a turntable comes into told apart.
pub fn record_options(state: &AppState) -> Vec<RecordOptionDto> {
    let session = lock(&state.session);
    let Some(session) = session.as_ref() else { return Vec::new() };
    let master = session
        .resolved
        .routing
        .any_mixed()
        .then_some(RecordOptionDto { source: RecordSource::Master, turntable: false });
    let inputs = session.info.input_channels;
    let turntables = session.resolved.deck_inputs;
    let pairs = (0..inputs.saturating_sub(1)).step_by(2).map(|first| RecordOptionDto {
        source: RecordSource::Input { first },
        turntable: turntables.contains(&Some(first)),
    });
    master.into_iter().chain(pairs).collect()
}

/// What a recording started without asking takes on the running audio: the inputs cabled to the
/// recording, else see [`preferred_source`].
fn preferred_on(state: &AppState) -> Option<RecordSource> {
    let cabled = lock(&state.session).as_ref().and_then(|s| s.resolved.record);
    if let Some(first) = cabled {
        return Some(RecordSource::Input { first });
    }
    let last = state.preferences.read(|p| p.mixer.record_source);
    preferred_source(&record_options(state), last)
}

impl Performing<'_> {
    /// The recording ended if one runs, else started on what was recorded last (see
    /// [`preferred_source`]).
    pub(super) fn record(&self) -> AppResult<()> {
        if lock(&self.state.recorder).is_some() {
            stop_recording(self.state);
            return Ok(());
        }
        let source = preferred_on(self.state).ok_or(AppError::NoRecordSource)?;
        let Some(app) = self.app else { return Ok(()) };
        let Some(library) = app.try_state::<Arc<LibraryService>>() else { return Ok(()) };
        start_recording(app, self.state, library.db.clone(), source).map(drop)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::bench::Bench;

    const MASTER: RecordSource = RecordSource::Master;

    fn pair(first: usize) -> RecordSource {
        RecordSource::Input { first }
    }

    /// Those of `sources` offered, a turntable coming in on all but the `free` inputs.
    fn offered(sources: &[RecordSource], free: &[usize]) -> Vec<RecordOptionDto> {
        let turntable = |source| matches!(source, RecordSource::Input { first } if !free.contains(&first));
        sources.iter().map(|&source| RecordOptionDto { source, turntable: turntable(source) }).collect()
    }

    #[test]
    fn a_recording_started_without_asking_takes_the_master_when_nothing_was_recorded() {
        assert_eq!(preferred_source(&offered(&[MASTER, pair(0)], &[0, 1]), None), Some(MASTER));
    }

    #[test]
    fn it_takes_again_the_inputs_recorded_last_while_no_turntable_comes_in_there() {
        assert_eq!(
            preferred_source(&offered(&[MASTER, pair(0), pair(4)], &[4, 5]), Some(pair(4))),
            Some(pair(4))
        );
        assert_eq!(preferred_source(&offered(&[MASTER, pair(0)], &[]), Some(pair(0))), Some(MASTER));
    }

    #[test]
    fn it_records_nothing_with_an_external_mixer_until_its_inputs_are_chosen() {
        assert_eq!(preferred_source(&offered(&[pair(0), pair(2)], &[]), None), None);
        assert_eq!(preferred_source(&offered(&[pair(0), pair(2)], &[]), Some(MASTER)), None);
        assert_eq!(preferred_source(&offered(&[pair(0)], &[6, 7]), Some(pair(6))), None);
    }

    #[test]
    fn the_record_key_says_when_there_is_nothing_it_may_take() {
        let bench = Bench::new();
        bench.state.update_preferences(|p| p.mixer.record_source = Some(pair(0)));
        // two decks on four inputs: a turntable on each pair, and an external mixer
        {
            let mut session = lock(&bench.state.session);
            let session = session.as_mut().unwrap();
            session.resolved.routing =
                prisme_engine::OutputRouting::external([Some(0), Some(2), None, None], Default::default());
            session.resolved.deck_inputs = [Some(0), Some(2), None, None];
        }
        assert!(matches!(bench.press("general.record", 1.0), Err(AppError::NoRecordSource)));
        lock(&bench.state.session).as_mut().unwrap().resolved.routing =
            prisme_engine::OutputRouting::default();
        assert_eq!(preferred_on(&bench.state), Some(MASTER));
    }
}

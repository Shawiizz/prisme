//! The mixer: its knobs and switches, the routing, the live sources, the recording.

use crate::actions::{fx, general};
use crate::dto::{FxChainName, FxUnitDto};
use crate::state::{lock, AppState};
use prisme_actions::knobs::{self, MixerKnobs};
use prisme_actions::scales::EqCut;
use prisme_actions::switch::LiveSource;
use prisme_actions::view::View;
use prisme_engine::{CrossfaderCurve, RecordSource, MAX_DECKS};
use serde::{Deserialize, Serialize};

/// A recording ended: where it went, and what could not be written.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS), ts(rename = "Recording"))]
pub struct RecordingDto {
    /// Its first file.
    pub path: String,
    /// The name of its first file, and the folder it is in.
    pub file_name: String,
    pub folder: String,
    /// The files it was written in: the first, then `… 2.wav` past 4 GB or an audio restart.
    pub parts: usize,
    pub seconds: f64,
    /// Tracks in its tracklist.
    pub tracks: usize,
    /// The name of the tracklist written beside it, if it could be.
    pub tracklist: Option<String>,
    /// Why the audio was not written whole, if it was not.
    pub failure: Option<RecordingFailureDto>,
}

/// Why a recording was not written whole.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS), ts(rename = "RecordingFailure"))]
pub enum RecordingFailureDto {
    DiskFull,
    /// Its file could not be written: a drive gone, a file locked.
    NotWritten,
    /// Its writer stopped unexpectedly.
    Stopped,
}

impl RecordingDto {
    /// A recording of `parts` files from `first`, its tracklist at `tracklist`.
    pub fn of(first: &std::path::Path, parts: usize, tracklist: Option<&std::path::Path>) -> Self {
        let name = |path: &std::path::Path| path.file_name().map(|n| n.to_string_lossy().into_owned());
        Self {
            path: first.display().to_string(),
            file_name: name(first).unwrap_or_default(),
            folder: first.parent().map(|f| f.display().to_string()).unwrap_or_default(),
            parts,
            seconds: 0.0,
            tracks: 0,
            tracklist: tracklist.and_then(name),
            failure: None,
        }
    }
}

/// A channel of the software mixer, before its fader. Gains are linear.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS), ts(rename = "ChannelStrip"))]
pub struct ChannelStripDto {
    pub trim: f32,
    /// Low, mid, high.
    pub eq: [f32; 3],
    pub kills: [bool; 3],
    /// -1 = low-pass closed, 0 = off, 1 = high-pass open.
    pub filter: f32,
}

impl Default for ChannelStripDto {
    fn default() -> Self {
        Self { trim: 1.0, eq: [1.0; 3], kills: [false; 3], filter: 0.0 }
    }
}

/// A live source of the software mixer as the backend knows it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS), ts(rename = "LiveState"))]
pub struct LiveStateDto {
    /// An input comes into it: a cable goes from a card's inputs to it.
    pub wired: bool,
    pub on: bool,
    pub cue: bool,
}

/// The mixer as the interface shows it: its knobs, the DJ's preferences of it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS), ts(rename = "MixerState"))]
pub struct MixerStateDto {
    /// The knobs beside the channels and the crossfader, as the screen shows them.
    pub knobs: MixerKnobs,
    /// Headphones: the cue on the left and the master on the right.
    pub split_cue: bool,
    /// What the EQ knobs do full left.
    pub eq_cut: EqCut,
    pub crossfader_curve: CrossfaderCurve,
    /// The crossfader's sides swapped.
    pub crossfader_reverse: bool,
    pub limiter: bool,
    pub talkover: bool,
    pub talkover_depth_db: f32,
    /// The last recording ended.
    pub last_recording: Option<RecordingDto>,
    pub unit: FxUnitDto,
    /// The chains of effects saved, to put back on a deck's or the unit's.
    pub fx_chains: Vec<FxChainName>,
}

impl MixerStateDto {
    /// The mixer of `state`, its knobs as `view` shows them.
    pub fn of(state: &AppState, view: &View) -> Self {
        let mixer = state.preferences.read(|p| p.mixer);
        Self {
            knobs: knobs::mixer(view),
            split_cue: mixer.split_cue,
            eq_cut: mixer.eq_cut,
            crossfader_curve: mixer.crossfader_curve,
            crossfader_reverse: mixer.crossfader_reverse,
            limiter: mixer.limiter,
            talkover: mixer.talkover,
            talkover_depth_db: mixer.talkover_depth_db,
            last_recording: lock(&state.recorded).clone(),
            unit: *lock(&state.unit),
            fx_chains: fx::saved_chains(state),
        }
    }
}

/// How the decks are heard on the running audio, and the live inputs the mixer takes.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS), ts(rename = "RoutingState"))]
pub struct RoutingStateDto {
    /// The software mixer is in use for some deck (or would be, the audio off).
    pub internal: bool,
    /// The trims, the EQ and the unit of effects act on the decks: it is, or something drives it
    /// beside an external mixer.
    pub channels: bool,
    /// Each deck goes through the software mixer: its channel is Prisme's.
    pub mixed: [bool; MAX_DECKS],
    pub mic: LiveStateDto,
    pub aux: LiveStateDto,
    /// Something is cabled to the recording: it is what is recorded, and nothing is asked.
    pub record_cabled: bool,
    /// What can be recorded on the running audio.
    pub record_options: Vec<RecordOptionDto>,
}

impl RoutingStateDto {
    /// How the decks of `state` are heard on the running audio, and the live inputs it takes.
    pub fn of(state: &AppState) -> Self {
        let routing = state.routing();
        let resolved = lock(&state.session).as_ref().map(|s| s.resolved);
        let switches = *lock(&state.live);
        let live = |source: LiveSource| {
            let switches = switches[source as usize];
            let wired = resolved.is_some_and(|r| match source {
                LiveSource::Mic => !r.mic.is_empty(),
                LiveSource::Aux => !r.aux.is_empty(),
            });
            LiveStateDto { wired, on: switches.on, cue: switches.cue }
        };
        Self {
            internal: state.software_mixer(),
            channels: state.channels_act(),
            mixed: std::array::from_fn(|deck| routing.decks[deck].mixer),
            mic: live(LiveSource::Mic),
            aux: live(LiveSource::Aux),
            record_cabled: resolved.is_some_and(|r| !r.record.is_empty()),
            record_options: general::record_options(state),
        }
    }
}

/// A source the Rec menu offers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS), ts(rename = "RecordOption"))]
pub struct RecordOptionDto {
    pub source: RecordSource,
    /// The inputs it is, if it is not the master.
    pub inputs: Option<RecordInputsDto>,
}

/// A pair of inputs, as its device has it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS), ts(rename = "RecordInputs"))]
pub struct RecordInputsDto {
    /// The name of the device, where the audio comes in by several.
    pub device: Option<String>,
    /// The first of the pair on it (0-based).
    pub first: usize,
    /// The deck whose record comes in there: its timecode would be recorded.
    pub deck: Option<usize>,
}

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS), ts(rename = "RecordingStatus"))]
pub struct RecordingStatusDto {
    pub seconds: f64,
    /// Audio the writer could not take in time (lost).
    pub dropped_seconds: f64,
}

//! What the actions see of the application at a moment: the engine's state, the decks'
//! settings and tracks, the mixer and what the actions keep between presses. An owned
//! snapshot, taken once for all the lights and values a tick shows; or, for one move of a
//! control, the part of it the move reads ([`Sees`]).

use crate::input::Faders;
use crate::perform::PerformView;
use crate::scales::EqCut;
use crate::stems::{Separation, StemMix};
use prisme_analysis::Key;
use prisme_control::{Band, CueMark, Effect, Side, Target, UnitOn, FX_SLOTS, HOT_CUES, MAX_DECKS};
use prisme_engine::{DeckStatus, EngineStatus, VinylMode};
use serde::{Deserialize, Serialize};

/// Slower than this, a deck under its record is still: a hand holding it, the record stopped.
const MOVING_SPEED: f64 = 0.05;

/// What the actions see of the application, part by part: a [`View`] taken whole for a tick,
/// or the application itself, read only as far as a move asks.
pub trait Sees {
    fn decks_in_use(&self) -> usize;
    /// The settings of `deck` (its track: [`Sees::track`]).
    fn deck(&self, deck: usize) -> DeckView;
    /// What the actions read of the track on `deck`.
    fn track(&self, deck: usize) -> Option<TrackView>;
    /// What the engine shows of `deck`.
    fn status(&self, deck: usize) -> DeckStatus;
    fn mixer(&self) -> MixerView;
    /// Where the faders over a few steps or silent at an end were last given.
    fn faders(&self) -> Faders;
    /// The slot of the effect chain of `deck` the effect knobs turn.
    fn fx_focus(&self, deck: usize) -> Option<usize>;
    fn quantize(&self) -> bool;
}

impl Sees for View {
    fn decks_in_use(&self) -> usize {
        self.decks_in_use
    }

    fn deck(&self, deck: usize) -> DeckView {
        self.decks[deck]
    }

    fn track(&self, deck: usize) -> Option<TrackView> {
        self.decks[deck].track
    }

    fn status(&self, deck: usize) -> DeckStatus {
        self.status.decks[deck]
    }

    fn mixer(&self) -> MixerView {
        self.mixer
    }

    fn faders(&self) -> Faders {
        self.faders
    }

    fn fx_focus(&self, deck: usize) -> Option<usize> {
        self.perform.decks[deck].fx_focus
    }

    fn quantize(&self) -> bool {
        self.quantize
    }
}

#[derive(Debug, Clone, Copy)]
pub struct View {
    /// The decks in use: two, or four.
    pub decks_in_use: usize,
    /// The engine's state; a stopped engine's while the audio is off.
    pub status: EngineStatus,
    pub decks: [DeckView; MAX_DECKS],
    pub mixer: MixerView,
    pub quantize: bool,
    /// The Auto DJ plays or mixes.
    pub auto_dj: bool,
    /// The file of a track to preview opens (the engine previews it once it is open).
    pub preview_opening: bool,
    /// The SYNC of a deck on a record matches the leader once instead of locking to it.
    pub sync_once_on_records: bool,
    pub perform: PerformView,
    /// Where the faders over a few steps or silent at an end were last given.
    pub faders: Faders,
}

/// An end of a loop: where it starts, or where it ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum LoopEdge {
    In,
    Out,
}

/// A deck's settings, and its track.
#[derive(Debug, Clone, Copy)]
pub struct DeckView {
    /// Its tempo fader's ratio.
    pub pitch: f64,
    /// The range of its tempo fader: its own, else the general one.
    pub tempo_range: f64,
    pub volume: f32,
    /// Heard in the headphones.
    pub cue: bool,
    pub key_lock: bool,
    pub fader_start: bool,
    pub vinyl: bool,
    /// How its record drives it, when it does.
    pub vinyl_mode: VinylMode,
    pub jog_scratch: bool,
    /// The end of its loop its jog wheel moves, while it plays one.
    pub loop_adjusted: Option<LoopEdge>,
    pub repeat: bool,
    pub mute: bool,
    pub passthrough: bool,
    pub side: Side,
    pub strip: Strip,
    pub fx: FxChain,
    pub sampler_gain: f32,
    /// The sampler slots holding a sound, a bit each.
    pub samples: u16,
    /// What its jumps go by and its sized loop lasts, in beats.
    pub size_beats: f64,
    pub track: Option<TrackView>,
}

/// A channel of the software mixer before its fader; gains are linear.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Strip {
    pub trim: f32,
    /// Low, mid, high.
    pub eq: [f32; 3],
    pub kills: [bool; 3],
    /// -1 the low-pass closed, 0 open, 1 the high-pass closed.
    pub filter: f32,
}

/// The place of `band` among a strip's.
pub fn band_index(band: Band) -> usize {
    match band {
        Band::Low => 0,
        Band::Mid => 1,
        Band::High => 2,
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FxChain {
    /// The whole chain on, each slot then as its own switch says.
    pub enabled: bool,
    pub slots: [FxSlot; FX_SLOTS],
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FxSlot {
    pub effect: Effect,
    pub enabled: bool,
    pub mix: f32,
    pub amount: f32,
    pub param2: f32,
    /// Its period in beats.
    pub beats: f32,
}

/// What the actions read of a deck's track.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TrackView {
    /// Of its beat grid.
    pub bpm: Option<f64>,
    pub key: Option<Key>,
    pub key_shift: i8,
    pub separation: Separation,
    pub stem_mix: StemMix,
    pub main_cue_s: Option<f64>,
    /// The colour of each hot cue set (`0xrrggbb`).
    pub hot_cues: [Option<u32>; HOT_CUES],
    /// Whether each mark of the intro and the outro is set, in the order of `CueMark`.
    pub marks: [bool; MARKS],
}

/// The marks of a track's intro and outro.
pub const MARKS: usize = CueMark::NAMED.len();

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MixerView {
    /// The decks mixed by Prisme, else each sent to its outputs, an external mixer's.
    pub internal: bool,
    /// The trims, the EQ and the unit of effects act on the decks: Prisme mixes, or something
    /// drives its mixer beside an external one.
    pub channels: bool,
    /// -1 full left, 1 full right.
    pub crossfader: f32,
    pub cue_mix: f32,
    pub split_cue: bool,
    pub headphone_gain: f32,
    /// What the EQ knobs do full left.
    pub eq_cut: EqCut,
    /// The curve that cuts only at the ends (else the smooth one).
    pub sharp_curve: bool,
    pub crossfader_reverse: bool,
    pub main_gain: f32,
    pub balance: f32,
    pub booth_gain: f32,
    pub mic: Live,
    pub aux: Live,
    pub talkover: bool,
    pub unit: Unit,
}

/// The unit of effects of the software mixer (each deck's own with an external one).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Unit {
    pub fx: FxChain,
    /// Played on the whole music of the master.
    pub master: bool,
    /// Played on each deck, after its fader.
    pub decks: [bool; MAX_DECKS],
}

impl Unit {
    /// Whether it is played on `on`.
    pub fn is_on(&self, on: UnitOn) -> bool {
        match on {
            UnitOn::Master => self.master,
            UnitOn::Deck(deck) => self.decks[deck],
        }
    }
}

/// A live source of the software mixer.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Live {
    pub level: f32,
    pub on: bool,
    pub cue: bool,
}

impl View {
    /// What the engine shows of `deck`, borrowed (see [`Sees::status`]).
    pub fn deck_status(&self, deck: usize) -> &DeckStatus {
        &self.status.decks[deck]
    }

    /// Whether `deck` is one of the decks in use.
    pub fn shows(&self, deck: usize) -> bool {
        deck < self.decks_in_use
    }

    /// Whether the audience hears what `target` sets: a deck's own settings while it plays, the
    /// others while any does.
    pub fn hears(&self, target: &Target) -> bool {
        match target.deck() {
            Some(deck) => plays(self.deck_status(deck)),
            None => self.status.decks[..self.status.deck_count].iter().any(plays),
        }
    }

    /// The deck `deck` is mixed with (see [`mixed_with`]).
    pub fn mixed_with(&self, deck: usize) -> usize {
        mixed_with(&self.status, deck)
    }

    /// The rate `deck` plays at (see [`tempo_rate`]).
    pub fn tempo_rate(&self, deck: usize) -> f64 {
        tempo_rate(self.deck_status(deck), self.decks[deck].pitch)
    }
}

/// The rate a deck at `status` plays at, gestures aside: the engine's for a track, which a
/// record or the sync may give it, else its tempo fader's (`pitch`).
pub fn tempo_rate(status: &DeckStatus, pitch: f64) -> f64 {
    if status.loaded {
        status.rate
    } else {
        pitch
    }
}

/// Whether the DJ hears or holds the track of a deck at `status`: it plays, or moves under its
/// record.
pub fn plays(status: &DeckStatus) -> bool {
    status.loaded && (status.playing || status.speed.abs() >= MOVING_SPEED)
}

/// Whether the record under a deck at `status` turns its track.
pub fn turns(status: &DeckStatus) -> bool {
    status.loaded && status.speed.abs() >= MOVING_SPEED
}

/// The deck `deck` is mixed with, the engine at `status`: another one playing, else the one
/// beside it (A and B, C and D).
pub fn mixed_with(status: &EngineStatus, deck: usize) -> usize {
    let running = &status.decks[..status.deck_count];
    running.iter().enumerate().position(|(d, s)| d != deck && s.playing).unwrap_or(deck ^ 1)
}

#[cfg(test)]
pub(crate) mod fixtures {
    use super::*;
    use crate::perform::PerformState;

    pub fn fx() -> FxChain {
        let slot =
            FxSlot { effect: Effect::Echo, enabled: false, mix: 0.5, amount: 0.5, param2: 0.5, beats: 1.0 };
        FxChain { enabled: true, slots: [slot; FX_SLOTS] }
    }

    pub fn deck() -> DeckView {
        DeckView {
            pitch: 1.0,
            tempo_range: 0.08,
            volume: 1.0,
            cue: false,
            key_lock: false,
            fader_start: false,
            vinyl: false,
            vinyl_mode: VinylMode::Absolute,
            jog_scratch: true,
            loop_adjusted: None,
            repeat: false,
            mute: false,
            passthrough: false,
            side: Side::Left,
            strip: Strip { trim: 1.0, eq: [1.0; 3], kills: [false; 3], filter: 0.0 },
            fx: fx(),
            sampler_gain: 1.0,
            samples: 0,
            size_beats: 4.0,
            track: None,
        }
    }

    pub fn track() -> TrackView {
        TrackView {
            bpm: Some(120.0),
            key: None,
            key_shift: 0,
            separation: Separation::None,
            stem_mix: StemMix::default(),
            main_cue_s: None,
            hot_cues: [None; HOT_CUES],
            marks: [false; MARKS],
        }
    }

    /// Two decks in use, the audio running, nothing loaded.
    pub fn view() -> View {
        let live = Live { level: 1.0, on: false, cue: false };
        let status = EngineStatus { deck_count: 2, ..EngineStatus::default() };
        View {
            decks_in_use: 2,
            status,
            decks: [deck(); MAX_DECKS],
            mixer: MixerView {
                internal: true,
                channels: true,
                crossfader: 0.0,
                cue_mix: 0.0,
                split_cue: false,
                headphone_gain: 1.0,
                eq_cut: EqCut::Whole,
                sharp_curve: false,
                crossfader_reverse: false,
                main_gain: 1.0,
                balance: 0.0,
                booth_gain: 1.0,
                mic: live,
                aux: live,
                talkover: false,
                unit: Unit { fx: fx(), master: false, decks: [false; MAX_DECKS] },
            },
            quantize: false,
            auto_dj: false,
            preview_opening: false,
            sync_once_on_records: false,
            perform: PerformState::default().view(Default::default()),
            faders: Faders::default(),
        }
    }

    /// `view` with a track loaded on `deck`, at `position_s` of `duration_s`, playing or not.
    pub fn loaded(mut view: View, deck: usize, position_s: f64, playing: bool) -> View {
        view.decks[deck].track = Some(track());
        let status = &mut view.status.decks[deck];
        (status.loaded, status.position_s, status.duration_s, status.playing) =
            (true, position_s, 300.0, playing);
        status.bpm = Some(120.0);
        status.rate = 1.0;
        view
    }
}

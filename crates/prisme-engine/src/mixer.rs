//! Where the decks go: each on its own outputs to an external mixer, or through the
//! software mixer (channel volumes, crossfader, the unit of effects, the live inputs, master
//! with its limiter and balance, booth, headphones).

use crate::channels::ChannelSet;
use crate::command::{CrossfaderSide, UnitTo};
use crate::live::{LiveInput, LiveSource, Talkover};
use crate::status::MAX_DECKS;
use prisme_dsp::{Beat, DelayLine, FxChain, Limiter, Smoothed};
use serde::{Deserialize, Serialize};
use std::f32::consts::FRAC_PI_2;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum MixMode {
    /// Each deck on its own output pair, for a hardware mixer: no software volume,
    /// crossfader or headphones.
    #[default]
    External,
    /// The software mixer: master and headphones.
    Internal,
}

/// Where a deck is heard: through the software mixer, and on the pairs of its own, to an
/// external mixer, apart from any volume or crossfader of Prisme.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DeckRoute {
    pub mixer: bool,
    pub direct: ChannelSet,
    /// Its trim, its EQ and the unit of effects act on it, on its own pairs too: always through
    /// the software mixer; with an external one, when something drives them.
    pub channel: bool,
}

/// Where everything is played, on the output channels the engine is given (the stereo pairs
/// are counted by their first channel).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OutputRouting {
    pub decks: [DeckRoute; MAX_DECKS],
    /// The software mixer's master.
    pub master: ChannelSet,
    /// The cued decks and the preview of the library, and the preview alone of what is not on
    /// the software mixer.
    pub headphones: ChannelSet,
    /// The booth monitors: the master at a level of their own.
    pub booth: ChannelSet,
}

impl OutputRouting {
    /// Every deck through the software mixer.
    pub fn software(master: ChannelSet, headphones: ChannelSet, booth: ChannelSet) -> Self {
        Self {
            decks: [DeckRoute { mixer: true, direct: ChannelSet::NONE, channel: true }; MAX_DECKS],
            master,
            headphones,
            booth,
        }
    }

    /// Every deck on the pair of its own, for an external mixer, the preview alone on
    /// `headphones`.
    pub fn external(deck_pairs: [Option<usize>; MAX_DECKS], headphones: ChannelSet) -> Self {
        Self {
            decks: deck_pairs.map(|pair| DeckRoute {
                mixer: false,
                direct: pair.map_or(ChannelSet::NONE, ChannelSet::pair),
                channel: false,
            }),
            master: ChannelSet::NONE,
            headphones,
            booth: ChannelSet::NONE,
        }
    }

    /// Whether any deck goes through the software mixer.
    pub fn any_mixed(&self) -> bool {
        self.decks.iter().any(|d| d.mixer)
    }

    /// Whether the trim, the EQ and the unit of effects act on any deck.
    pub fn any_channel(&self) -> bool {
        self.decks.iter().any(|d| d.channel)
    }

    /// How the decks are mixed: by the software mixer if any goes through it.
    pub fn mode(&self) -> MixMode {
        if self.any_mixed() {
            MixMode::Internal
        } else {
            MixMode::External
        }
    }
}

impl Default for OutputRouting {
    /// The software mixer, which works on any device: master on 1-2 and headphones on 3-4,
    /// no booth.
    fn default() -> Self {
        Self::software(ChannelSet::pair(0), ChannelSet::pair(2), ChannelSet::NONE)
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum CrossfaderCurve {
    /// Equal power: a smooth blend with no dip in the middle.
    #[default]
    Smooth,
    /// Both decks at full volume except at the very ends, for cutting while scratching.
    Sharp,
}

/// Sharp curve: the travel at each end over which a deck is cut.
const SHARP_CUT: f32 = 0.04;
/// Highest master level: just below full scale.
const LIMITER_THRESHOLD: f32 = 0.98;
/// How fast the balance, the booth level and a mute follow their keys (s).
const GLIDE_S: f32 = 0.02;

/// A level the DJ moves, reached over the block after it moved from where the last block
/// left it: no step, so no click nor zipper noise, and a cut no longer than a block.
#[derive(Clone, Copy)]
pub(crate) struct Ramp {
    from: f32,
    to: f32,
}

impl Ramp {
    /// Down to silence.
    pub(crate) const OUT: Self = Self { from: 1.0, to: 0.0 };

    pub(crate) fn new(gain: f32) -> Self {
        Self { from: gain, to: gain }
    }

    /// The next block goes from where the last one ended to `gain`.
    pub(crate) fn next(&mut self, gain: f32) {
        self.from = self.to;
        self.to = gain;
    }

    fn is_steady(&self) -> bool {
        self.from == self.to
    }

    /// The gain of frame `i` of a block of `frames`.
    #[inline]
    pub(crate) fn at(&self, i: usize, frames: usize) -> f32 {
        self.to + (self.from - self.to) * (frames - 1 - i) as f32 / frames as f32
    }

    /// Puts it on a block, interleaved stereo.
    pub(crate) fn apply(&self, block: &mut [f32]) {
        let frames = block.len() / 2;
        for (i, frame) in block.chunks_exact_mut(2).enumerate() {
            let gain = self.at(i, frames);
            frame[0] *= gain;
            frame[1] *= gain;
        }
    }
}

pub(crate) struct Mixer {
    pub(crate) routing: OutputRouting,
    /// -1.0 = full left, 1.0 = full right.
    pub(crate) crossfader: f32,
    pub(crate) curve: CrossfaderCurve,
    /// The sides swapped: towards the left, the decks on the right come in.
    pub(crate) crossfader_reverse: bool,
    limiter: Limiter,
    /// The gain the limiter gave each frame of the block.
    limiter_gains: Vec<f32>,
    /// Keep the headphones in time with the master, which the limiter delays.
    cue_delay: DelayLine,
    music_delay: DelayLine,
    pub(crate) master_gain: f32,
    /// The master gain over the block.
    master: Ramp,
    /// -1 = the master on the left only, 1 = on the right only.
    balance: Smoothed,
    booth_gain: Smoothed,
    /// Headphones: 0 = cued decks only, 1 = master only.
    pub(crate) cue_mix: f32,
    /// The blend over the block.
    cue: Ramp,
    /// Headphones: the cue on the left and the master on the right, each in mono.
    pub(crate) split_cue: bool,
    pub(crate) headphone_gain: f32,
    /// The headphone gain over the block.
    headphones: Ramp,
    pub(crate) mic: LiveInput,
    pub(crate) aux: LiveInput,
    pub(crate) talkover: Talkover,
    /// Each deck heard (1) or muted (0) in the master, or on its own output.
    unmuted: [Smoothed; MAX_DECKS],
    /// The mute of the deck being added, frame by frame, while it glides.
    mute_gains: Vec<f32>,
    /// Each deck's channel fader times its side of the crossfader, over the block.
    faders: [Ramp; MAX_DECKS],
    /// The effects played on the decks and the aux line it is given, together.
    unit: FxChain,
    unit_to: UnitTo,
    /// How much of each deck, and of the aux line, goes through the unit rather than straight
    /// to the master: 0 or 1, gliding when what it is on changes.
    sent: [Smoothed; MAX_DECKS],
    aux_sent: Smoothed,
    unit_bus: Vec<f32>,
    /// The unit's effects again, for each deck on the pairs of its own, and how much of it goes
    /// through them.
    own_units: [FxChain; MAX_DECKS],
    own_sent: [Smoothed; MAX_DECKS],
    own_bus: Vec<f32>,
    own_unit_bus: Vec<f32>,
    master_bus: Vec<f32>,
    /// The master without the microphone, for the headphones: the DJ does not hear their own
    /// voice there, late, unless they cue it.
    music_bus: Vec<f32>,
    cue_bus: Vec<f32>,
}

/// What the mixer needs to know about a deck for one block.
pub(crate) struct DeckMix<'a> {
    pub(crate) audio: &'a [f32],
    pub(crate) volume: f32,
    pub(crate) side: CrossfaderSide,
    pub(crate) cue: bool,
    /// The beat its effects follow.
    pub(crate) beat: Beat,
}

impl Mixer {
    pub(crate) fn new(max_block_frames: usize, sample_rate: f32) -> Self {
        let limiter = Limiter::new(sample_rate, LIMITER_THRESHOLD);
        Self {
            routing: OutputRouting::default(),
            crossfader: 0.0,
            curve: CrossfaderCurve::Smooth,
            crossfader_reverse: false,
            limiter_gains: vec![1.0; max_block_frames],
            cue_delay: DelayLine::new(limiter.latency()),
            music_delay: DelayLine::new(limiter.latency()),
            limiter,
            master_gain: 1.0,
            master: Ramp::new(1.0),
            balance: Smoothed::new(0.0, GLIDE_S, sample_rate),
            booth_gain: Smoothed::new(1.0, GLIDE_S, sample_rate),
            cue_mix: 0.0,
            cue: Ramp::new(0.0),
            split_cue: false,
            headphone_gain: 1.0,
            headphones: Ramp::new(1.0),
            mic: LiveInput::new(max_block_frames, sample_rate).centred(),
            aux: LiveInput::new(max_block_frames, sample_rate),
            talkover: Talkover::new(sample_rate),
            unmuted: std::array::from_fn(|_| Smoothed::new(1.0, GLIDE_S, sample_rate)),
            mute_gains: vec![1.0; max_block_frames],
            faders: [Ramp::new(1.0); MAX_DECKS],
            unit: FxChain::new(sample_rate, max_block_frames),
            unit_to: UnitTo::default(),
            sent: std::array::from_fn(|_| Smoothed::new(0.0, GLIDE_S, sample_rate)),
            aux_sent: Smoothed::new(0.0, GLIDE_S, sample_rate),
            unit_bus: vec![0.0; max_block_frames * 2],
            own_units: std::array::from_fn(|_| FxChain::new(sample_rate, max_block_frames)),
            own_sent: std::array::from_fn(|_| Smoothed::new(0.0, GLIDE_S, sample_rate)),
            own_bus: vec![0.0; max_block_frames * 2],
            own_unit_bus: vec![0.0; max_block_frames * 2],
            master_bus: vec![0.0; max_block_frames * 2],
            music_bus: vec![0.0; max_block_frames * 2],
            cue_bus: vec![0.0; max_block_frames * 2],
        }
    }

    pub(crate) fn set_limiter(&mut self, enabled: bool) {
        if enabled && !self.limiter.is_enabled() {
            self.cue_delay.clear();
            self.music_delay.clear();
        }
        self.limiter.set_enabled(enabled);
    }

    pub(crate) fn set_balance(&mut self, balance: f32) {
        self.balance.set(balance.clamp(-1.0, 1.0));
    }

    pub(crate) fn set_booth_gain(&mut self, gain: f32) {
        self.booth_gain.set(gain.max(0.0));
    }

    pub(crate) fn set_mute(&mut self, deck: usize, muted: bool) {
        if let Some(unmuted) = self.unmuted.get_mut(deck) {
            unmuted.set(if muted { 0.0 } else { 1.0 });
        }
    }

    pub(crate) fn set_unit_to(&mut self, to: UnitTo) {
        self.unit_to = to;
        let level = |on: bool| if on { 1.0 } else { 0.0 };
        for sent in [&mut self.sent, &mut self.own_sent] {
            for (deck, sent) in sent.iter_mut().enumerate() {
                sent.set(level(to.takes(deck)));
            }
        }
        self.aux_sent.set(level(to.master));
    }

    /// The unit's effects, wherever they are played: set alike.
    pub(crate) fn units(&mut self) -> impl Iterator<Item = &mut FxChain> {
        std::iter::once(&mut self.unit).chain(&mut self.own_units)
    }

    pub(crate) fn unit_to(&self) -> UnitTo {
        self.unit_to
    }

    pub(crate) fn live(&mut self, source: LiveSource) -> &mut LiveInput {
        match source {
            LiveSource::Mic => &mut self.mic,
            LiveSource::Aux => &mut self.aux,
        }
    }

    /// Takes the block of the live inputs out of the interleaved input.
    pub(crate) fn read_live(&mut self, input: &[f32], in_ch: usize, offset: usize, frames: usize) {
        self.mic.read(input, in_ch, offset, frames);
        self.aux.read(input, in_ch, offset, frames);
    }

    pub(crate) fn begin(&mut self, frames: usize) {
        self.master_bus[..frames * 2].fill(0.0);
        self.unit_bus[..frames * 2].fill(0.0);
        self.cue_bus[..frames * 2].fill(0.0);
        self.master.next(self.master_gain);
        self.cue.next(self.cue_mix.clamp(0.0, 1.0));
        self.headphones.next(self.headphone_gain);
    }

    /// Adds deck `index` (stereo, interleaved) to the pairs of its own and to the buses of the
    /// software mixer, as it is routed; muted, to the headphones only.
    pub(crate) fn add_deck(&mut self, index: usize, deck: DeckMix<'_>, out: &mut [f32], out_channels: usize) {
        let (n, frames) = (deck.audio.len(), deck.audio.len() / 2);
        let route = self.routing.decks[index];
        let fader = deck.volume * self.crossfader_gain(deck.side);
        self.faders[index].next(fader);
        // the mute glides once a block, whichever way the deck goes
        let steady = self.unmuted[index].is_settled().then(|| self.unmuted[index].target());
        if steady.is_none() {
            for gain in &mut self.mute_gains[..frames] {
                *gain = self.unmuted[index].tick();
            }
        }
        let (steady, mutes) = (steady, &self.mute_gains);
        let mute = |i: usize| steady.unwrap_or(mutes[i]);
        if !route.direct.is_empty() {
            let gain = self.master;
            let audio = if route.channel {
                let (own, unit) = (&mut self.own_bus[..n], &mut self.own_unit_bus[..n]);
                own.fill(0.0);
                unit.fill(0.0);
                split(deck.audio, own, unit, &mut self.own_sent[index], |_| 1.0);
                self.own_units[index].process(unit, deck.beat);
                accumulate(own, unit, 1.0);
                &*own
            } else {
                deck.audio
            };
            match steady.filter(|_| gain.is_steady()) {
                Some(level) => route.direct.play(audio, out, out_channels, |_| [gain.to * level; 2]),
                None => route.direct.play(audio, out, out_channels, |i| [gain.at(i, frames) * mute(i); 2]),
            }
        }
        if route.mixer {
            let gain = self.faders[index];
            let (master, unit) = (&mut self.master_bus[..n], &mut self.unit_bus[..n]);
            let sent = &mut self.sent[index];
            let level = steady.filter(|_| gain.is_steady()).map(|level| gain.to * level);
            match (level, sent.is_settled()) {
                (Some(level), true) => {
                    let bus = if sent.target() > 0.0 { unit } else { master };
                    accumulate(bus, deck.audio, level);
                }
                _ => split(deck.audio, master, unit, sent, |i| gain.at(i, frames) * mute(i)),
            }
            if deck.cue {
                accumulate(&mut self.cue_bus[..n], deck.audio, 1.0);
            }
        }
    }

    /// Writes the buses of the internal mixer to their outputs: the music (the decks and the
    /// aux line, what the unit is on through its effects at `beat`, ducked under the
    /// microphone) and the microphone, limited, to the master with its balance and to the
    /// booth; the cued sources and the music to the headphones, blended or split.
    pub(crate) fn finish(&mut self, frames: usize, out: &mut [f32], out_channels: usize, beat: Beat) {
        let live = self.mic.is_active() || self.aux.is_active();
        if !self.routing.any_mixed() && !live {
            return;
        }
        let n = frames * 2;
        let (master, unit) = (&mut self.master_bus[..n], &mut self.unit_bus[..n]);
        if self.aux_sent.is_settled() {
            self.aux.mix_into(if self.aux_sent.target() > 0.0 { &mut *unit } else { &mut *master });
        } else if self.aux.is_heard() {
            // the music bus, written over below, holds the aux line until it is shared out
            let aux = &mut self.music_bus[..n];
            aux.fill(0.0);
            self.aux.mix_into(aux);
            split(aux, master, unit, &mut self.aux_sent, |_| 1.0);
        }
        self.unit.process(unit, beat);
        accumulate(master, unit, 1.0);
        self.talkover.duck(master, self.mic.is_on());
        self.music_bus[..n].copy_from_slice(master);
        self.mic.mix_into(master);
        let master_gain = self.master;
        for (i, frame) in master.chunks_exact_mut(2).enumerate() {
            let gain = master_gain.at(i, frames);
            frame[0] *= gain;
            frame[1] *= gain;
        }
        let gains = &mut self.limiter_gains[..frames];
        self.limiter.process_reporting(master, gains);
        let master = &self.master_bus[..n];
        if !self.routing.master.is_empty() {
            let balance = &mut self.balance;
            self.routing.master.play(master, out, out_channels, |_| {
                let b = balance.tick();
                [(1.0 - b).min(1.0), (1.0 + b).min(1.0)]
            });
        }
        if !self.routing.booth.is_empty() {
            let booth = &mut self.booth_gain;
            self.routing.booth.play(master, out, out_channels, |_| [booth.tick(); 2]);
        }
        if !self.routing.headphones.is_empty() {
            let first = self.routing.headphones;
            let cue = &mut self.cue_bus[..n];
            self.mic.cue_into(cue);
            self.aux.cue_into(cue);
            let music = &mut self.music_bus[..n];
            if self.limiter.is_enabled() {
                self.cue_delay.process(cue);
                self.music_delay.process(music);
            }
            for (frame, gain) in music.chunks_exact_mut(2).zip(gains.iter()) {
                frame[0] *= gain;
                frame[1] *= gain;
            }
            let (headphones, mix) = (self.headphones, self.cue);
            if self.split_cue {
                for (i, (c, m)) in cue.chunks_exact_mut(2).zip(music.chunks_exact(2)).enumerate() {
                    c[0] = (c[0] + c[1]) * 0.5;
                    c[1] = (m[0] + m[1]) * 0.5 * master_gain.at(i, frames);
                }
                first.play(cue, out, out_channels, |i| [headphones.at(i, frames); 2]);
            } else {
                first.play(cue, out, out_channels, |i| {
                    [(1.0 - mix.at(i, frames)) * headphones.at(i, frames); 2]
                });
                first.play(music, out, out_channels, |i| {
                    [mix.at(i, frames) * headphones.at(i, frames) * master_gain.at(i, frames); 2]
                });
            }
        }
    }

    /// Adds the preview (stereo, interleaved) to the headphones, at their level, whether the
    /// decks go through the software mixer or not.
    pub(crate) fn add_preview(&self, audio: &[f32], out: &mut [f32], out_channels: usize) {
        let (headphones, frames) = (self.headphones, audio.len() / 2);
        self.routing.headphones.play(audio, out, out_channels, |i| [headphones.at(i, frames); 2]);
    }

    /// The master of the software mixer for the block just finished (silence in
    /// external mode).
    pub(crate) fn master(&self, frames: usize) -> &[f32] {
        &self.master_bus[..frames * 2]
    }

    /// Gain of the crossfader for a deck on `side`.
    pub(crate) fn crossfader_gain(&self, side: CrossfaderSide) -> f32 {
        side_gain(side, self.crossfader, self.crossfader_reverse, self.curve)
    }
}

/// The crossfader's gain on a deck on `side`, the crossfader at `position` (-1 left, 1 right),
/// its sides swapped if `reverse`, by `curve`.
pub fn side_gain(side: CrossfaderSide, position: f32, reverse: bool, curve: CrossfaderCurve) -> f32 {
    // how far the crossfader is towards the right, 0..1
    let position = if reverse { -position } else { position };
    let x = (position.clamp(-1.0, 1.0) + 1.0) * 0.5;
    match side {
        CrossfaderSide::Center => 1.0,
        CrossfaderSide::Left => crossfader_gain(x, curve),
        CrossfaderSide::Right => crossfader_gain(1.0 - x, curve),
    }
}

/// The gain of a deck the crossfader is `away` from (0 on its side, 1 on the other), by `curve`.
fn crossfader_gain(away: f32, curve: CrossfaderCurve) -> f32 {
    match curve {
        CrossfaderCurve::Smooth => (away * FRAC_PI_2).cos(),
        CrossfaderCurve::Sharp => ((1.0 - away) / SHARP_CUT).min(1.0),
    }
}

/// Adds `audio` at the gain of each frame, given its index, to the master or to the unit's
/// bus, shared out between them as `sent` goes from 0 (the master) to 1 (the unit).
fn split(
    audio: &[f32],
    master: &mut [f32],
    unit: &mut [f32],
    sent: &mut Smoothed,
    mut gain: impl FnMut(usize) -> f32,
) {
    let buses = master.chunks_exact_mut(2).zip(unit.chunks_exact_mut(2));
    for (i, ((m, u), frame)) in buses.zip(audio.chunks_exact(2)).enumerate() {
        let (g, s) = (gain(i), sent.tick());
        let (to_master, to_unit) = (g * (1.0 - s), g * s);
        m[0] += frame[0] * to_master;
        m[1] += frame[1] * to_master;
        u[0] += frame[0] * to_unit;
        u[1] += frame[1] * to_unit;
    }
}

fn accumulate(bus: &mut [f32], audio: &[f32], gain: f32) {
    for (b, s) in bus.iter_mut().zip(audio) {
        *b += s * gain;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn deck(audio: &[f32], side: CrossfaderSide, cue: bool) -> DeckMix<'_> {
        DeckMix { audio, volume: 1.0, side, cue, beat: Beat::DEFAULT }
    }

    #[test]
    fn crossfader_is_equal_power() {
        let mut m = Mixer::new(4, 48_000.0);
        m.crossfader = -1.0;
        assert!((m.crossfader_gain(CrossfaderSide::Left) - 1.0).abs() < 1e-6);
        assert!(m.crossfader_gain(CrossfaderSide::Right).abs() < 1e-6);
        m.crossfader = 0.0;
        let (l, r) = (m.crossfader_gain(CrossfaderSide::Left), m.crossfader_gain(CrossfaderSide::Right));
        assert!((l * l + r * r - 1.0).abs() < 1e-5);
        assert_eq!(m.crossfader_gain(CrossfaderSide::Center), 1.0);
    }

    #[test]
    fn a_reversed_crossfader_swaps_its_sides() {
        let mut m = Mixer::new(4, 48_000.0);
        m.crossfader = -1.0;
        m.crossfader_reverse = true;
        assert!(m.crossfader_gain(CrossfaderSide::Left).abs() < 1e-6);
        assert!((m.crossfader_gain(CrossfaderSide::Right) - 1.0).abs() < 1e-6);
        assert_eq!(m.crossfader_gain(CrossfaderSide::Center), 1.0);
    }

    #[test]
    fn sharp_crossfader_cuts_only_at_the_ends() {
        let mut m = Mixer::new(4, 48_000.0);
        m.curve = CrossfaderCurve::Sharp;
        m.crossfader = 0.0;
        assert_eq!(
            (m.crossfader_gain(CrossfaderSide::Left), m.crossfader_gain(CrossfaderSide::Right)),
            (1.0, 1.0)
        );
        m.crossfader = 0.9;
        assert_eq!(m.crossfader_gain(CrossfaderSide::Left), 1.0, "still in");
        m.crossfader = 1.0;
        assert_eq!(m.crossfader_gain(CrossfaderSide::Left), 0.0, "cut");
    }

    #[test]
    fn external_mode_sends_each_deck_to_its_own_outputs() {
        let mut m = Mixer::new(1, 48_000.0);
        m.routing = OutputRouting::external([Some(0), Some(2), Some(4), Some(6)], ChannelSet::NONE);
        m.crossfader = -1.0;
        let mut out = [0.0f32; 4];
        m.begin(1);
        m.add_deck(0, deck(&[0.1, 0.2], CrossfaderSide::Left, false), &mut out, 4);
        m.add_deck(1, deck(&[0.3, 0.4], CrossfaderSide::Right, false), &mut out, 4);
        m.finish(1, &mut out, 4, Beat::DEFAULT);
        assert_eq!(out, [0.1, 0.2, 0.3, 0.4], "no crossfader in external mode");
    }

    #[test]
    fn internal_mode_mixes_the_master_and_cues_the_headphones() {
        let mut m = Mixer::new(1, 48_000.0);
        m.set_limiter(false);
        m.crossfader = -1.0;
        let mut out = [0.0f32; 4];
        m.begin(1);
        m.add_deck(0, deck(&[0.1, 0.1], CrossfaderSide::Left, false), &mut out, 4);
        m.add_deck(1, deck(&[0.3, 0.3], CrossfaderSide::Right, true), &mut out, 4);
        m.finish(1, &mut out, 4, Beat::DEFAULT);
        assert!((out[0] - 0.1).abs() < 1e-6, "deck 2 is faded out of the master");
        assert!((out[2] - 0.3).abs() < 1e-6, "but heard in the headphones");

        m.cue_mix = 1.0;
        let mut out = [0.0f32; 4];
        m.begin(1);
        m.add_deck(0, deck(&[0.1, 0.1], CrossfaderSide::Left, false), &mut out, 4);
        m.add_deck(1, deck(&[0.3, 0.3], CrossfaderSide::Right, true), &mut out, 4);
        m.finish(1, &mut out, 4, Beat::DEFAULT);
        assert!((out[2] - 0.1).abs() < 1e-6, "headphones on the master");
    }

    #[test]
    fn a_muted_deck_glides_out_of_the_master_and_stays_in_the_headphones() {
        let mut m = Mixer::new(1, 48_000.0);
        m.set_limiter(false);
        m.cue_mix = 0.0;
        let play = |m: &mut Mixer, blocks: usize| {
            let mut out = [0.0f32; 4];
            for _ in 0..blocks {
                out = [0.0; 4];
                m.begin(1);
                m.add_deck(0, deck(&[0.5, 0.5], CrossfaderSide::Center, true), &mut out, 4);
                m.finish(1, &mut out, 4, Beat::DEFAULT);
            }
            out
        };
        m.set_mute(0, true);
        let first = play(&mut m, 1);
        assert!(first[0] > 0.4, "no click: it glides out {}", first[0]);
        let out = play(&mut m, 4_800);
        assert_eq!(out[0], 0.0, "out of the master");
        assert!((out[2] - 0.5).abs() < 1e-6, "still in the headphones");

        m.routing = OutputRouting::external([Some(0), Some(2), Some(4), Some(6)], ChannelSet::NONE);
        assert_eq!(play(&mut m, 1)[0], 0.0, "nor on its own output");
        m.set_mute(0, false);
        assert!((play(&mut m, 4_800)[0] - 0.5).abs() < 1e-6, "heard again");
    }

    #[test]
    fn levels_glide_over_a_block_rather_than_click() {
        type Change = fn(&mut Mixer, &mut f32);
        let changes: [(Change, usize); 5] = [
            (|_, volume| *volume = 0.0, 0),
            (|m, _| m.crossfader = 1.0, 0),
            (|m, _| m.master_gain = 0.0, 0),
            (|m, _| m.headphone_gain = 0.0, 2),
            (|m, _| m.cue_mix = 1.0, 2),
        ];
        let audio = [0.5f32; 128];
        for (n, (change, channel)) in changes.into_iter().enumerate() {
            let mut m = Mixer::new(64, 48_000.0);
            m.set_limiter(false);
            m.cue_mix = 0.5;
            let play = |m: &mut Mixer, volume: f32| -> Vec<f32> {
                let mut out = vec![0.0f32; 64 * 4];
                m.begin(64);
                let side = CrossfaderSide::Left;
                let deck = DeckMix { audio: &audio, volume, side, cue: false, beat: Beat::DEFAULT };
                m.add_deck(0, deck, &mut out, 4);
                m.finish(64, &mut out, 4, Beat::DEFAULT);
                out.chunks_exact(4).map(|f| f[channel]).collect()
            };
            let mut volume = 1.0;
            let before = *play(&mut m, volume).last().unwrap();
            change(&mut m, &mut volume);
            let glide = play(&mut m, volume);
            let after = play(&mut m, volume)[0];
            assert!((before - after).abs() > 0.1, "change {n}: {before} -> {after}");
            let heard: Vec<f32> = std::iter::once(before).chain(glide.iter().copied()).collect();
            let step = heard.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max);
            assert!(step <= (before - after).abs() / 32.0, "change {n}: a step of {step}");
            assert_eq!(glide[63], after, "change {n}");
        }
    }

    #[test]
    fn split_headphones_have_the_cue_on_the_left_and_the_master_on_the_right() {
        let mut m = Mixer::new(1, 48_000.0);
        m.set_limiter(false);
        m.crossfader = -1.0;
        m.split_cue = true;
        m.cue_mix = 0.3;
        let mut out = [0.0f32; 4];
        m.begin(1);
        m.add_deck(0, deck(&[0.1, 0.3], CrossfaderSide::Left, false), &mut out, 4);
        m.add_deck(1, deck(&[0.4, 0.2], CrossfaderSide::Right, true), &mut out, 4);
        m.finish(1, &mut out, 4, Beat::DEFAULT);
        assert!((out[2] - 0.3).abs() < 1e-6, "the cued deck in mono: {}", out[2]);
        assert!((out[3] - 0.2).abs() < 1e-6, "the master in mono, whatever the blend: {}", out[3]);
    }

    #[test]
    fn the_cue_stays_in_time_with_the_limited_master() {
        let mut m = Mixer::new(64, 48_000.0);
        m.cue_mix = 0.5;
        let mut impulse = [0.0f32; 128];
        impulse[0] = 0.5;
        impulse[1] = 0.5;
        let mut out = vec![0.0f32; 64 * 4];
        let mut heard = Vec::new();
        for block in 0..4 {
            out.fill(0.0);
            m.begin(64);
            let audio = if block == 0 { impulse } else { [0.0; 128] };
            m.add_deck(0, deck(&audio, CrossfaderSide::Center, true), &mut out, 4);
            m.finish(64, &mut out, 4, Beat::DEFAULT);
            heard.extend(out.chunks_exact(4).map(|f| (f[0], f[2])));
        }
        let master_at = heard.iter().position(|(master, _)| *master > 0.1).unwrap();
        let phones_at = heard.iter().position(|(_, phones)| *phones > 0.1).unwrap();
        assert_eq!(master_at, m.limiter.latency());
        assert_eq!(phones_at, master_at, "one click in the headphones, not two");
        assert!((heard[phones_at].1 - 0.5).abs() < 1e-6, "cue and master add up");
    }

    #[test]
    fn a_deck_on_the_software_mixer_and_a_direct_one_mix_apart() {
        let mut m = Mixer::new(1, 48_000.0);
        m.set_limiter(false);
        m.routing = OutputRouting::default();
        m.routing.decks[1] = DeckRoute { mixer: false, direct: ChannelSet::pairs([4, 6]), channel: false };
        let mut out = [0.0f32; 8];
        m.begin(1);
        m.add_deck(0, deck(&[0.1, 0.1], CrossfaderSide::Center, false), &mut out, 8);
        m.add_deck(1, deck(&[0.3, 0.3], CrossfaderSide::Center, false), &mut out, 8);
        m.finish(1, &mut out, 8, Beat::DEFAULT);
        assert!((out[0] - 0.1).abs() < 1e-6, "the mixer's master has deck 1 only");
        assert!(out[2].abs() < 1e-6, "and no headphones to cue");
        assert!((out[4] - 0.3).abs() < 1e-6 && (out[6] - 0.3).abs() < 1e-6, "deck 2 on both its pairs");
    }

    #[test]
    fn nothing_is_mixed_while_no_deck_nor_live_input_goes_through_the_mixer() {
        let mut m = Mixer::new(1, 48_000.0);
        m.routing = OutputRouting::external([Some(0), Some(2), None, None], ChannelSet::pair(4));
        let mut out = [0.0f32; 6];
        m.begin(1);
        m.add_deck(0, deck(&[0.1, 0.2], CrossfaderSide::Center, true), &mut out, 6);
        m.finish(1, &mut out, 6, Beat::DEFAULT);
        assert_eq!(out, [0.1, 0.2, 0.0, 0.0, 0.0, 0.0], "a cued deck off the mixer is not in the headphones");
    }
}

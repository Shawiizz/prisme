//! The effects of the pads, each played while its pad is held: a roll, an echo or a filter on the
//! beat, a colour, or one to leave by (the record braked, spun back, what just played echoing away),
//! which puts the others off. Let go, the deck's own sound is back, and an echo rings out. Each is
//! there once: of two pads of the same, the last one pressed is heard.

use super::delay::DelayBuffer;
use super::echo::Echo;
use super::gate::{Bitcrusher, Gate};
use super::modulation::{AutoFilter, Flanger, CYCLE_PERIODS};
use super::reverb::Reverb;
use super::{Beat, Knobs, Params, PARAM2_DEFAULT, SILENT};
use crate::smooth::Smoothed;
use crate::svf::{Coefficients, Svf, BUTTERWORTH_Q};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PadKind {
    /// What plays from the press, for its length, then again and again.
    Roll,
    /// The same, backwards.
    ReverseRoll,
    /// Cut on the beat.
    Trans,
    /// Crushed, then without its lows.
    Crush,
    /// Narrowed to its middle.
    Sweep,
    /// Its highs cut and let back over its length.
    Filter,
    /// Swept once over its length.
    Flanger,
    /// Its highs repeated.
    DubEcho,
    /// Repeated inside its length.
    MultiTap,
    Echo,
    /// A room for its middle and its highs.
    Space,
    Reverb,
    /// The record slowed to a stop over its length.
    Brake,
    /// The record spun back, slower and slower over its length.
    Backspin,
    /// Silent, its last length repeated and fading.
    EchoOut,
}

impl PadKind {
    /// One after the other as they are heard, those to leave by last.
    pub const ALL: [PadKind; 15] = [
        PadKind::Roll,
        PadKind::ReverseRoll,
        PadKind::Trans,
        PadKind::Crush,
        PadKind::Sweep,
        PadKind::Filter,
        PadKind::Flanger,
        PadKind::DubEcho,
        PadKind::MultiTap,
        PadKind::Echo,
        PadKind::Space,
        PadKind::Reverb,
        PadKind::Brake,
        PadKind::Backspin,
        PadKind::EchoOut,
    ];

    /// Whether it takes the place of the deck's sound, and puts the other effects off.
    pub fn leaves(self) -> bool {
        matches!(self, PadKind::Brake | PadKind::Backspin | PadKind::EchoOut)
    }

    /// Whether it adds to the sound sent to it, and rings out once let go.
    fn is_sent(self) -> bool {
        use PadKind::{DubEcho, MultiTap, Reverb, Space};
        matches!(self, DubEcho | MultiTap | PadKind::Echo | Space | Reverb)
    }
}

/// An effect as its pad has it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PadEffect {
    pub kind: PadKind,
    /// Its length, for one on the beat.
    pub beats: f32,
    /// How much of it is heard, 0..1: alone from the middle on.
    pub level: f32,
    /// Its colour, or the size of its room, 0..1.
    pub value: f32,
}

impl PadEffect {
    /// How much of it is heard against the deck's sound.
    fn mix(self) -> f32 {
        let of = match self.kind {
            PadKind::Roll | PadKind::ReverseRoll | PadKind::Trans | PadKind::Echo | PadKind::Reverb => {
                self.level
            }
            PadKind::DubEcho | PadKind::Space => self.value,
            _ => 1.0,
        };
        (of * 2.0).min(1.0)
    }

    /// The knobs of the effect of the chain it is made with, if it is, and its period in beats.
    fn settings(self) -> (Knobs, f32) {
        let (amount, param2, beats) = match self.kind {
            PadKind::Trans => (1.0, 1.0 - self.level, self.beats),
            PadKind::Filter | PadKind::Flanger => (self.level, PARAM2_DEFAULT, self.beats / CYCLE_PERIODS),
            PadKind::Echo => (ECHO_FEEDBACK, PARAM2_DEFAULT, self.beats),
            PadKind::DubEcho => (between(DUB_FEEDBACK, self.value), PARAM2_DEFAULT, DUB_BEATS),
            PadKind::Space => (between(SPACE_ROOM, self.value), PARAM2_DEFAULT, 1.0),
            _ => (self.value, PARAM2_DEFAULT, 1.0),
        };
        (Knobs { amount, param2 }, beats)
    }
}

/// How fast an effect comes in and goes.
const GLIDE_S: f32 = 0.01;
/// The ends of what is repeated fade over it, for want of meeting.
const SEAM_S: f32 = 0.002;
/// How long a roll can be, and how far back a record can be spun.
const TAKE_S: f32 = 4.0;
const PAST_S: f32 = 12.0;
const ECHO_FEEDBACK: f32 = 0.6;
/// The dub echo's delay, and its feedback from the first colour to the last.
const DUB_BEATS: f32 = 0.5;
const DUB_FEEDBACK: (f32, f32) = (0.4, 0.9);
/// Where the lows are cut, from the first colour to the last.
const CRUSH_HZ: (f32, f32) = (20.0, 1_200.0);
const DUB_HZ: (f32, f32) = (400.0, 2_500.0);
const SPACE_HZ: (f32, f32) = (150.0, 1_200.0);
/// What the sweep lets through, narrower and narrower.
const SWEEP_LOW_HZ: (f32, f32) = (20.0, 900.0);
const SWEEP_HIGH_HZ: (f32, f32) = (20_000.0, 1_100.0);
/// The size of the space, from the first colour to the last.
const SPACE_ROOM: (f32, f32) = (0.4, 0.9);
/// How much of itself what echoes away keeps at each repeat.
const AWAY: f32 = 0.6;
/// A record spun back leaves at this speed, reached in this time.
const SPIN_SPEED: f32 = 4.0;
const SPIN_S: f32 = 0.08;
/// Below this speed, a record is heard fainter and fainter.
const FAINT_SPEED: f32 = 0.2;

fn between((from, to): (f32, f32), at: f32) -> f32 {
    from + (to - from) * at
}

fn hz((from, to): (f32, f32), at: f32) -> f32 {
    from * (to / from).powf(at)
}

/// An effect as its pad was last pressed.
struct Voice {
    effect: PadEffect,
    /// The pad that holds it.
    pad: Option<usize>,
    /// How much of it is heard, or of the sound goes to it.
    gain: Smoothed,
    /// Frames since the press.
    at: usize,
    /// Its length then, in frames: a tempo that changes meanwhile leaves it.
    length: usize,
    /// How far behind the deck its record is, braked or spun back, in frames.
    lag: f64,
    /// The last frame it played, none since it is silent, and how far from it the first is once
    /// pressed again: that jump glides away.
    last: Option<[f32; 2]>,
    jump: [f32; 2],
    sounding: bool,
    quiet_frames: usize,
}

impl Voice {
    fn new(kind: PadKind, sample_rate: f32) -> Self {
        Self {
            effect: PadEffect { kind, beats: 1.0, level: 0.0, value: 0.0 },
            pad: None,
            gain: Smoothed::new(0.0, GLIDE_S, sample_rate),
            at: 0,
            length: 0,
            lag: 0.0,
            last: None,
            jump: [0.0; 2],
            sounding: false,
            quiet_frames: 0,
        }
    }

    fn let_go(&mut self) {
        self.pad = None;
        self.gain.set(0.0);
    }

    /// Has `wet`, played `at` frames after the press, go on from the last frame played before it.
    fn smooth(&mut self, wet: &mut [f32], at: usize, fade: f32) {
        let Some(&[left, right]) = wet.first_chunk() else { return };
        if at == 0 {
            self.jump = self.last.map_or([0.0; 2], |last| [last[0] - left, last[1] - right]);
        }
        for (n, frame) in (at..fade as usize).zip(wet.chunks_exact_mut(2)) {
            let share = 1.0 - n as f32 / fade;
            frame[0] += self.jump[0] * share;
            frame[1] += self.jump[1] * share;
        }
        self.last = wet.last_chunk().copied();
    }
}

/// A cut of the lows or of the highs, both sides.
#[derive(Default)]
struct Cut([Svf; 2]);

impl Cut {
    fn lows(&mut self, stereo: &mut [f32], hz: f32, sample_rate: f32) {
        self.run(stereo, hz, sample_rate, |out| out.high);
    }

    fn highs(&mut self, stereo: &mut [f32], hz: f32, sample_rate: f32) {
        self.run(stereo, hz, sample_rate, |out| out.low);
    }

    fn run(&mut self, stereo: &mut [f32], hz: f32, sample_rate: f32, side: fn(crate::svf::Outputs) -> f32) {
        let c = Coefficients::new(hz, BUTTERWORTH_Q, sample_rate);
        for frame in stereo.chunks_exact_mut(2) {
            for (sample, channel) in frame.iter_mut().zip(&mut self.0) {
                *sample = side(channel.process(&c, *sample));
            }
        }
    }
}

/// What played from a press, for a length, played again and again.
struct Take(DelayBuffer);

impl Take {
    /// Takes the frames of `stereo` until it has `length` of them since the press, `at` frames ago,
    /// then plays them in their place, faded over `fade` where they do not meet.
    fn play(&mut self, stereo: &mut [f32], at: usize, length: usize, backwards: bool, fade: f32) {
        for (n, frame) in (at..).zip(stereo.chunks_exact_mut(2)) {
            let from_start = n % length;
            let to_end = length - 1 - from_start;
            let to_seam = if n < length {
                self.0.push([frame[0], frame[1]]);
                to_end
            } else {
                let ago = if backwards { from_start } else { to_end };
                frame.copy_from_slice(&self.0.read(ago as f64));
                from_start.min(to_end)
            };
            scale(frame, (to_seam as f32 / fade).min(1.0));
        }
    }
}

fn scale(frame: &mut [f32], gain: f32) {
    frame.iter_mut().for_each(|sample| *sample *= gain);
}

/// The pads' effects of a deck.
pub struct PadRack {
    sample_rate: f32,
    voices: [Voice; PadKind::ALL.len()],
    /// The deck's sound of late, before any of them: what those to leave by play.
    past: DelayBuffer,
    knobs: Vec<Knobs>,
    wet: Vec<f32>,
    roll: Take,
    reverse_roll: Take,
    trans: Gate,
    crush: Bitcrusher,
    crush_cut: Cut,
    sweep: [Cut; 2],
    filter: AutoFilter,
    flanger: Flanger,
    dub: Echo,
    dub_cut: Cut,
    taps: DelayBuffer,
    echo: Echo,
    space: Reverb,
    space_cut: Cut,
    reverb: Reverb,
}

impl PadRack {
    pub fn new(sample_rate: f32, max_block_frames: usize) -> Self {
        let seconds = |s: f32| DelayBuffer::new((s * sample_rate) as usize + 2);
        Self {
            sample_rate,
            voices: PadKind::ALL.map(|kind| Voice::new(kind, sample_rate)),
            past: seconds(PAST_S),
            knobs: vec![Knobs::default(); max_block_frames],
            wet: vec![0.0; max_block_frames * 2],
            roll: Take(seconds(TAKE_S)),
            reverse_roll: Take(seconds(TAKE_S)),
            trans: Gate::default(),
            crush: Bitcrusher::default(),
            crush_cut: Cut::default(),
            sweep: Default::default(),
            filter: AutoFilter::default(),
            flanger: Flanger::new(sample_rate),
            dub: Echo::new(sample_rate),
            dub_cut: Cut::default(),
            taps: seconds(TAKE_S),
            echo: Echo::new(sample_rate),
            space: Reverb::new(sample_rate),
            space_cut: Cut::default(),
            reverb: Reverb::new(sample_rate),
        }
    }

    /// `pad` is pressed: it has `effect`.
    pub fn press(&mut self, pad: usize, effect: PadEffect) {
        if effect.kind.leaves() {
            self.voices.iter_mut().for_each(Voice::let_go);
        }
        if !self.voices[effect.kind as usize].sounding {
            self.reset(effect.kind);
        }
        match effect.kind {
            PadKind::Roll => self.roll.0.reset(),
            PadKind::ReverseRoll => self.reverse_roll.0.reset(),
            _ => {}
        }
        let voice = &mut self.voices[effect.kind as usize];
        (voice.effect, voice.pad, voice.sounding) = (effect, Some(pad), true);
        (voice.at, voice.lag, voice.quiet_frames) = (0, 0.0, 0);
        voice.gain.set(1.0);
    }

    /// `pad` is let go: nothing changes if another pad of the same effect was pressed since.
    pub fn release(&mut self, pad: usize) {
        let Some(voice) = self.voices.iter_mut().find(|v| v.pad == Some(pad)) else { return };
        voice.let_go();
        if voice.effect.kind.leaves() {
            // the deck comes back alone, without what still rang out underneath
            for voice in &mut self.voices {
                voice.sounding &= voice.pad.is_some() || voice.effect.kind.leaves();
            }
        }
    }

    /// The pads whose effects are held.
    pub fn held(&self) -> impl Iterator<Item = usize> + '_ {
        self.voices.iter().filter_map(|voice| voice.pad)
    }

    /// Applies the effects held, and those that ring out, to interleaved stereo, in place.
    pub fn process(&mut self, stereo: &mut [f32], beat: Beat) {
        for frame in stereo.chunks_exact(2) {
            self.past.push([frame[0], frame[1]]);
        }
        for kind in PadKind::ALL {
            if self.voices[kind as usize].sounding {
                self.play(kind, stereo, beat);
            }
        }
    }

    fn play(&mut self, kind: PadKind, stereo: &mut [f32], beat: Beat) {
        let rate = self.sample_rate;
        let frames = stereo.len() / 2;
        let voice = &mut self.voices[kind as usize];
        let effect = voice.effect;
        if voice.at == 0 {
            let longest = (TAKE_S * rate) as usize;
            voice.length = ((effect.beats * beat.seconds * rate) as usize).clamp(4, longest);
        }
        let (at, length, fade) = (voice.at, voice.length, SEAM_S * rate);
        let wet = &mut self.wet[..stereo.len()];
        wet.copy_from_slice(stereo);
        if kind.is_sent() {
            wet.chunks_exact_mut(2).for_each(|frame| scale(frame, voice.gain.tick()));
        }
        let (knobs, period_beats) = effect.settings();
        self.knobs[..frames].fill(knobs);
        let params = Params {
            knobs: &self.knobs[..frames],
            period_s: period_beats * beat.seconds,
            phase: beat.phase,
            beat_s: beat.seconds,
            sample_rate: rate,
        };
        match kind {
            PadKind::Roll => self.roll.play(wet, at, length, false, fade),
            PadKind::ReverseRoll => self.reverse_roll.play(wet, at, length, true, fade),
            PadKind::Trans => self.trans.process(wet, &params),
            PadKind::Crush => {
                self.crush.process(wet, &params);
                self.crush_cut.lows(wet, hz(CRUSH_HZ, effect.value), rate);
            }
            PadKind::Sweep => {
                let [lows, highs] = &mut self.sweep;
                lows.lows(wet, hz(SWEEP_LOW_HZ, effect.value), rate);
                highs.highs(wet, hz(SWEEP_HIGH_HZ, effect.value), rate);
            }
            PadKind::Filter => self.filter.process(wet, &params),
            PadKind::Flanger => self.flanger.process(wet, &params),
            PadKind::DubEcho => {
                self.dub_cut.lows(wet, hz(DUB_HZ, effect.value), rate);
                self.dub.process(wet, &params);
            }
            PadKind::MultiTap => {
                // those at the quarters of the length come first, then those between
                let gains = [(effect.level * 2.0).min(1.0), (effect.level * 2.0 - 1.0).max(0.0)];
                for frame in wet.chunks_exact_mut(2) {
                    self.taps.push([frame[0], frame[1]]);
                    frame.fill(0.0);
                    for tap in (1..8).filter(|tap| gains[tap % 2] > 0.0) {
                        let repeat = self.taps.read((length * tap / 8) as f64);
                        frame[0] += repeat[0] * gains[tap % 2];
                        frame[1] += repeat[1] * gains[tap % 2];
                    }
                }
            }
            PadKind::Echo => self.echo.process(wet, &params),
            PadKind::Space => {
                self.space_cut.lows(wet, hz(SPACE_HZ, effect.value), rate);
                self.space.process(wet, &params);
            }
            PadKind::Reverb => self.reverb.process(wet, &params),
            PadKind::Brake | PadKind::Backspin => {
                let turning = SPIN_S * rate;
                for (n, frame) in wet.chunks_exact_mut(2).enumerate() {
                    let since = (at + n) as f32;
                    let left = (1.0 - since / length as f32).max(0.0);
                    let speed = match kind {
                        PadKind::Brake => left,
                        _ if since < turning => 1.0 - (1.0 + SPIN_SPEED) * since / turning,
                        _ => -SPIN_SPEED * left,
                    };
                    voice.lag += f64::from(1.0 - speed);
                    frame.copy_from_slice(&self.past.read((frames - 1 - n) as f64 + voice.lag));
                    scale(frame, (speed.abs() / FAINT_SPEED).min(1.0));
                }
            }
            PadKind::EchoOut => {
                for (n, frame) in wet.chunks_exact_mut(2).enumerate() {
                    let (repeat, from_start) = ((at + n) / length, (at + n) % length);
                    let ago = frames - 1 - n + (repeat + 1) * length;
                    if ago + 2 > self.past.capacity() {
                        frame.fill(0.0);
                        continue;
                    }
                    frame.copy_from_slice(&self.past.read(ago as f64));
                    let to_seam = from_start.min(length - 1 - from_start);
                    scale(frame, AWAY.powi(repeat as i32) * (to_seam as f32 / fade).min(1.0));
                }
            }
        }
        voice.at = voice.at.saturating_add(frames);
        let mix = effect.mix();
        if kind.is_sent() {
            let mut loudest = 0.0f32;
            for (s, w) in stereo.iter_mut().zip(wet.iter()) {
                *s += w * mix;
                loudest = loudest.max(w.abs());
            }
            voice.quiet_frames = if loudest < SILENT { voice.quiet_frames.saturating_add(frames) } else { 0 };
            // silent for as long as a repeat takes to come, nothing is left to hear
            let repeat = length.max((DUB_BEATS * beat.seconds * rate) as usize);
            voice.sounding = voice.pad.is_some() || voice.quiet_frames <= repeat;
        } else {
            voice.smooth(wet, at, fade);
            for (s, w) in stereo.chunks_exact_mut(2).zip(wet.chunks_exact(2)) {
                let share = voice.gain.tick() * mix;
                s[0] += (w[0] - s[0]) * share;
                s[1] += (w[1] - s[1]) * share;
            }
            voice.sounding = voice.pad.is_some() || !voice.gain.is_settled();
        }
    }

    /// Has `kind` start from silence.
    fn reset(&mut self, kind: PadKind) {
        self.voices[kind as usize].gain.reset(0.0);
        self.voices[kind as usize].last = None;
        match kind {
            PadKind::Trans => self.trans = Gate::default(),
            PadKind::Crush => (self.crush, self.crush_cut) = Default::default(),
            PadKind::Sweep => self.sweep = Default::default(),
            PadKind::Filter => self.filter = AutoFilter::default(),
            PadKind::Flanger => self.flanger.reset(),
            PadKind::DubEcho => {
                self.dub.reset();
                self.dub_cut = Cut::default();
            }
            PadKind::MultiTap => self.taps.reset(),
            PadKind::Echo => self.echo.reset(),
            PadKind::Space => {
                self.space.reset();
                self.space_cut = Cut::default();
            }
            PadKind::Reverb => self.reverb.reset(),
            PadKind::Roll | PadKind::ReverseRoll | PadKind::Brake | PadKind::Backspin | PadKind::EchoOut => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{rms, sine};

    const RATE: f32 = 48_000.0;
    /// A beat of [`Beat::DEFAULT`], in frames.
    const BEAT: usize = 24_000;
    const BLOCK: usize = 256;
    /// Two pads.
    const A: usize = 0;
    const B: usize = 1;

    fn effect(kind: PadKind, beats: f32, level: f32, value: f32) -> PadEffect {
        PadEffect { kind, beats, level, value }
    }

    fn rack() -> PadRack {
        PadRack::new(RATE, BLOCK)
    }

    /// Runs `input` (one side, both the same) through the rack.
    fn run(rack: &mut PadRack, input: &[f32]) -> Vec<f32> {
        let mut stereo: Vec<f32> = input.iter().flat_map(|&v| [v, v]).collect();
        for block in stereo.chunks_mut(BLOCK * 2) {
            rack.process(block, Beat::DEFAULT);
        }
        stereo.chunks_exact(2).map(|f| f[0]).collect()
    }

    /// The numbers of the frames from `from`, as sound: each tells when it was played.
    fn count(from: usize, frames: usize) -> Vec<f32> {
        (from..from + frames).map(|n| n as f32).collect()
    }

    fn click(frames: usize) -> Vec<f32> {
        let mut signal = vec![0.0; frames];
        signal[0] = 1.0;
        signal
    }

    /// The gain of `effect` held for a sine at `freq`, in dB.
    fn gain_db(effect: PadEffect, freq: f64) -> f64 {
        let mut rack = rack();
        rack.press(A, effect);
        let mut signal = sine(freq, RATE.into(), RATE as usize);
        let before = rms(&signal, BEAT);
        for block in signal.chunks_mut(BLOCK * 2) {
            rack.process(block, Beat::DEFAULT);
        }
        20.0 * (rms(&signal, BEAT) / before).log10()
    }

    #[test]
    fn with_no_pad_held_the_sound_is_as_it_comes() {
        let input = count(0, 4_096);
        assert_eq!(run(&mut rack(), &input), input);
    }

    #[test]
    fn a_roll_repeats_what_played_from_the_press_until_it_is_let_go() {
        let (mut rack, half) = (rack(), BEAT / 2);
        rack.press(A, effect(PadKind::Roll, 0.5, 0.5, 0.0));
        let out = run(&mut rack, &count(0, half * 3));
        assert_eq!(out[..half - 100], count(0, half - 100), "taken as it plays");
        for repeat in [1, 2] {
            assert_eq!(out[repeat * half + 1_000], 1_000.0);
        }
        rack.release(A);
        let after = run(&mut rack, &count(half * 3, 4_096));
        assert_eq!(after[4_000], (half * 3 + 4_000) as f32, "the deck went on underneath");
    }

    #[test]
    fn a_roll_has_no_click_where_it_starts_again() {
        for kind in [PadKind::Roll, PadKind::ReverseRoll] {
            let mut rack = rack();
            // a tone that does not come back to where it was after an eighth of a beat
            let tone: Vec<f32> = sine(441.7, RATE.into(), BEAT).chunks_exact(2).map(|f| f[0]).collect();
            rack.press(A, effect(kind, 0.125, 0.5, 0.0));
            let out = run(&mut rack, &tone);
            let steps = out.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max);
            assert!(steps < 0.08, "{kind:?}: {steps}");
        }
    }

    #[test]
    fn a_roll_pressed_over_another_has_no_click_either() {
        for block in [32, BLOCK] {
            let mut rack = PadRack::new(RATE, BLOCK);
            let tone = sine(441.7, RATE.into(), BEAT);
            let mut out = Vec::new();
            for (at, block) in tone.chunks(block * 2).enumerate() {
                // one pad after the other, none let go
                if at % (4_000 / block.len()) == 0 {
                    let beats = [0.125, 0.0625][at / (4_000 / block.len()) % 2];
                    rack.press(A, effect(PadKind::ReverseRoll, beats, 0.5, 0.0));
                }
                let mut block = block.to_vec();
                rack.process(&mut block, Beat::DEFAULT);
                out.extend(block.chunks_exact(2).map(|f| f[0]));
            }
            let steps = out.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max);
            assert!(steps < 0.1, "{block}: {steps}");
        }
    }

    #[test]
    fn a_reverse_roll_plays_it_backwards() {
        let (mut rack, quarter) = (rack(), BEAT / 4);
        rack.press(A, effect(PadKind::ReverseRoll, 0.25, 0.5, 0.0));
        let out = run(&mut rack, &count(0, quarter * 3));
        assert_eq!(out[quarter + 1_000], (quarter - 1 - 1_000) as f32);
        assert_eq!(out[2 * quarter + 1_000], (quarter - 1 - 1_000) as f32);
    }

    #[test]
    fn trans_cuts_half_of_each_length() {
        let mut rack = rack();
        rack.press(A, effect(PadKind::Trans, 0.5, 0.5, 0.0));
        let out = run(&mut rack, &vec![1.0; BEAT * 2]);
        let silent = out[BEAT..].iter().filter(|v| v.abs() < 0.01).count();
        assert!((silent as f32 / BEAT as f32 - 0.5).abs() < 0.03, "{silent}");
    }

    #[test]
    fn a_multi_tap_delay_repeats_inside_its_length() {
        let taps = |level: f32| -> Vec<usize> {
            let mut rack = rack();
            rack.press(A, effect(PadKind::MultiTap, 1.0, level, 0.0));
            run(&mut rack, &vec![0.0; 4_800]);
            let out = run(&mut rack, &click(BEAT * 2));
            (1..out.len()).filter(|&n| out[n] > 0.5).map(|n| n * 8 / BEAT).collect()
        };
        assert_eq!(taps(0.5), [2, 4, 6], "at its quarters");
        assert_eq!(taps(1.0), [1, 2, 3, 4, 5, 6, 7]);
    }

    #[test]
    fn an_echo_rings_out_once_let_go_and_then_costs_nothing() {
        let mut rack = rack();
        rack.press(A, effect(PadKind::Echo, 0.25, 0.3, 0.0));
        run(&mut rack, &vec![0.0; 4_800]);
        let out = run(&mut rack, &click(BEAT / 2));
        assert!(
            out[BEAT / 4 - 4..BEAT / 4 + 4].iter().any(|v| (0.5..0.65).contains(v)),
            "a quarter beat later"
        );
        rack.release(A);
        assert!(run(&mut rack, &vec![0.0; BEAT / 2]).iter().any(|v| *v > 0.05));
        run(&mut rack, &vec![0.0; BEAT * 8]);
        assert!(rack.voices.iter().all(|v| !v.sounding));
    }

    #[test]
    fn the_sweep_keeps_the_middle_and_the_crush_cuts_the_lows() {
        let sweep = |freq| gain_db(effect(PadKind::Sweep, 0.0, 0.0, 0.8), freq);
        assert!(sweep(900.0) > -3.0 && sweep(60.0) < -20.0 && sweep(10_000.0) < -20.0);
        let crush = |freq| gain_db(effect(PadKind::Crush, 0.0, 0.0, 0.8), freq);
        assert!(crush(3_000.0) > -3.0 && crush(60.0) < -20.0);
    }

    #[test]
    fn the_dub_echo_and_the_space_leave_the_lows_as_they_are() {
        for kind in [PadKind::DubEcho, PadKind::Space] {
            assert!(gain_db(effect(kind, 0.0, 0.0, 0.3), 50.0).abs() < 1.0, "{kind:?}");
        }
    }

    #[test]
    fn a_brake_slows_to_silence_and_the_deck_is_back_where_it_would_be() {
        let mut rack = rack();
        run(&mut rack, &count(0, BEAT));
        rack.press(A, effect(PadKind::Brake, 0.5, 0.0, 0.0));
        let out = run(&mut rack, &count(BEAT, BEAT));
        let speed = |at: usize| (out[at + 100] - out[at]) / 100.0;
        assert!((speed(2_000) - 0.83).abs() < 0.03 && (speed(6_000) - 0.5).abs() < 0.03);
        assert!(out[BEAT / 2 + 10..].iter().all(|v| *v == 0.0), "stopped");
        rack.release(A);
        let after = run(&mut rack, &count(BEAT * 2, 4_096));
        assert_eq!(after[4_000], (BEAT * 2 + 4_000) as f32);
    }

    #[test]
    fn a_backspin_goes_back_through_what_played() {
        let mut rack = rack();
        run(&mut rack, &count(0, BEAT * 8));
        rack.press(A, effect(PadKind::Backspin, 4.0, 0.0, 0.0));
        let out = run(&mut rack, &count(BEAT * 8, BEAT * 4 + 10));
        let speed = |at: usize| (out[at + 100] - out[at]) / 100.0;
        assert!(speed(4_800) < -3.5 && speed(BEAT * 2) > -2.2 && speed(BEAT * 2) < -1.8);
        assert_eq!(*out.last().unwrap(), 0.0);
    }

    #[test]
    fn echoing_away_repeats_the_last_length_fainter_and_fainter() {
        let (mut rack, half) = (rack(), BEAT / 2);
        run(&mut rack, &vec![1.0; BEAT]);
        rack.press(A, effect(PadKind::EchoOut, 0.5, 0.0, 0.0));
        let out = run(&mut rack, &vec![0.7; BEAT * 26]);
        for (repeat, gain) in [(0, 1.0), (1, AWAY), (2, AWAY * AWAY)] {
            assert!((out[repeat * half + half / 2] - gain).abs() < 1e-3, "{repeat}");
        }
        assert!(out[BEAT * 11..].iter().all(|v| v.abs() < 1e-3), "and nothing of what plays since");
    }

    #[test]
    fn of_two_pads_of_one_effect_the_last_pressed_is_heard() {
        let mut rack = rack();
        rack.press(A, effect(PadKind::Roll, 0.5, 0.5, 0.0));
        run(&mut rack, &count(0, BEAT));
        rack.press(B, effect(PadKind::Roll, 0.25, 0.5, 0.0));
        rack.release(A);
        let out = run(&mut rack, &count(BEAT, BEAT));
        assert_eq!(out[BEAT / 4 + 1_000], (BEAT + 1_000) as f32, "taken from its press, still held");
    }

    #[test]
    fn one_to_leave_by_puts_the_others_off() {
        let mut rack = rack();
        rack.press(A, effect(PadKind::Echo, 0.5, 1.0, 0.0));
        run(&mut rack, &vec![1.0; BEAT]);
        rack.press(B, effect(PadKind::EchoOut, 0.5, 0.0, 0.0));
        run(&mut rack, &vec![1.0; BEAT]);
        rack.release(B);
        let out = run(&mut rack, &vec![1.0; BEAT]);
        assert!(out[4_000..].iter().all(|v| *v == 1.0), "the deck alone is back");
    }
}

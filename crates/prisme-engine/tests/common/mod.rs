//! A test rig: the engine fed by synthetic turntables, block by block.

#![allow(dead_code)]

use prisme_engine::{create, Command, DeckStatus, Engine, EngineConfig, EngineController};
use prisme_media::TrackAudio;
use prisme_timecode::testing::SignalGenerator;
use prisme_timecode::{TimecodeFormat, SERATO_CV02_A};
use std::sync::Arc;

pub const SR: u32 = 48_000;
pub const BLOCK: usize = 256;
const DECKS: usize = 2;

pub fn silent_track(seconds: f64) -> Arc<TrackAudio> {
    constant_track(seconds, 0.0)
}

/// A track whose every sample is `level`: easy to follow through the mixer.
pub fn constant_track(seconds: f64, level: f32) -> Arc<TrackAudio> {
    Arc::new(TrackAudio::from_interleaved(44_100, vec![level; (seconds * 44_100.0) as usize * 2]))
}

/// A 440 Hz sine of amplitude `level`.
pub fn sine_track(seconds: f64, level: f32) -> Arc<TrackAudio> {
    let frames = (seconds * 44_100.0) as usize;
    let sine = (0..frames).map(|i| (i as f32 * std::f32::consts::TAU * 440.0 / 44_100.0).sin() * level);
    Arc::new(TrackAudio::from_interleaved(44_100, sine.flat_map(|v| [v, v]).collect()))
}

/// A record on a turntable, turning at `speed`, or as `motion` says at each instant (seconds
/// since the rig started).
pub struct Turntable {
    pub generator: SignalGenerator,
    pub speed: f64,
    pub motion: Option<Box<dyn FnMut(f64) -> f64>>,
}

pub struct Rig {
    engine: Engine,
    pub controller: EngineController,
    pub turntables: [Option<Turntable>; DECKS],
    /// The record [`Rig::turntable`] puts on each turntable.
    pub records: [&'static TimecodeFormat; DECKS],
    deck_signal: Vec<f32>,
    input: Vec<f32>,
    input_channels: usize,
    /// A constant level on input channels, beside the turntables (a microphone, a line).
    input_levels: Vec<(usize, f32)>,
    output: Vec<f32>,
    output_channels: usize,
    /// Frames run so far.
    frames: usize,
}

impl Rig {
    pub fn new() -> Self {
        Self::with_outputs(2)
    }

    pub fn with_outputs(output_channels: usize) -> Self {
        Self::with_channels(DECKS * 2, output_channels)
    }

    /// A device with `input_channels` (the turntables on the first ones) and `output_channels`.
    pub fn with_channels(input_channels: usize, output_channels: usize) -> Self {
        Self::build(input_channels, output_channels, [&SERATO_CV02_A; DECKS])
    }

    /// Each deck reading `records`, as are the records put on the turntables.
    pub fn with_records(records: [&'static TimecodeFormat; DECKS]) -> Self {
        Self::build(DECKS * 2, 2, records)
    }

    fn build(
        input_channels: usize,
        output_channels: usize,
        records: [&'static TimecodeFormat; DECKS],
    ) -> Self {
        // a snapshot after every block, so that positions read by the tests are exact
        let mut config =
            EngineConfig { status_rate_hz: f64::INFINITY, ..EngineConfig::new(SR, DECKS, &SERATO_CV02_A) };
        config.timecodes[..DECKS].copy_from_slice(&records);
        let (engine, controller) = create(config);
        Self {
            engine,
            controller,
            turntables: [None, None],
            records,
            deck_signal: Vec::new(),
            input: vec![0.0; BLOCK * input_channels],
            input_channels,
            input_levels: Vec::new(),
            output: vec![0.0; BLOCK * output_channels],
            output_channels,
            frames: 0,
        }
    }

    /// Puts a record on `deck`'s turntable at `start_s` on the record.
    pub fn turntable(&mut self, deck: usize, start_s: f64, speed: f64) {
        let generator = SignalGenerator::new(self.records[deck], SR, start_s * 1000.0, 600_000.0);
        self.turntables[deck] = Some(Turntable { generator, speed, motion: None });
    }

    pub fn set_turntable_speed(&mut self, deck: usize, speed: f64) {
        self.turntables[deck].as_mut().expect("a turntable").speed = speed;
    }

    pub fn send(&mut self, c: Command) {
        assert!(self.controller.send(c).is_ok());
    }

    /// One deck more, as the engine plays.
    pub fn add_deck(&mut self) {
        let config = *self.engine.config();
        assert!(self.controller.add_deck(&config, &SERATO_CV02_A).is_ok());
    }

    /// The last deck out, as the engine plays.
    pub fn remove_deck(&mut self) {
        assert!(self.controller.remove_deck().is_ok());
    }

    /// Runs whole blocks for about `seconds`; returns the exact time run.
    pub fn run(&mut self, seconds: f64) -> f64 {
        let blocks = (seconds * SR as f64 / BLOCK as f64).round() as usize;
        let channels = self.input_channels;
        for _ in 0..blocks {
            self.input.fill(0.0);
            for frame in self.input.chunks_exact_mut(channels) {
                for &(channel, level) in &self.input_levels {
                    frame[channel] = level;
                }
            }
            for (deck, turntable) in self.turntables.iter_mut().enumerate() {
                let Some(t) = turntable else { continue };
                self.deck_signal.clear();
                let (speed, start) = (t.speed, self.frames);
                match t.motion.as_mut() {
                    Some(motion) => t.generator.render(
                        BLOCK,
                        |i| motion((start + i) as f64 / SR as f64),
                        &mut self.deck_signal,
                    ),
                    None => t.generator.render(BLOCK, |_| speed, &mut self.deck_signal),
                }
                for (frame, lr) in self.input.chunks_exact_mut(channels).zip(self.deck_signal.chunks_exact(2))
                {
                    frame[deck * 2] = lr[0];
                    frame[deck * 2 + 1] = lr[1];
                }
            }
            self.engine.process(&self.input, channels, &mut self.output, self.output_channels);
            self.frames += BLOCK;
        }
        (blocks * BLOCK) as f64 / SR as f64
    }

    /// Puts a constant `level` on input `channel` from now on.
    pub fn set_input_level(&mut self, channel: usize, level: f32) {
        self.input_levels.retain(|&(c, _)| c != channel);
        self.input_levels.push((channel, level));
    }

    /// Gives `deck`'s record a motion of its own (see [`Turntable::motion`]).
    pub fn set_turntable_motion(&mut self, deck: usize, motion: impl FnMut(f64) -> f64 + 'static) {
        self.turntables[deck].as_mut().expect("a turntable").motion = Some(Box::new(motion));
    }

    /// The last block, interleaved over the output channels.
    pub fn output(&self) -> &[f32] {
        &self.output
    }

    /// The first frame of the last block, one value per output channel.
    pub fn output_frame(&self) -> &[f32] {
        &self.output[..self.output_channels]
    }

    /// Runs for about `seconds` and returns the RMS level of the first output channel.
    pub fn run_rms(&mut self, seconds: f64) -> f32 {
        let blocks = (seconds * SR as f64 / BLOCK as f64).round().max(1.0) as usize;
        let mut sum = 0.0;
        for _ in 0..blocks {
            self.run(BLOCK as f64 / SR as f64);
            sum += self.output.iter().step_by(self.output_channels).map(|v| v * v).sum::<f32>();
        }
        (sum / (blocks * BLOCK) as f32).sqrt()
    }

    pub fn deck(&mut self, deck: usize) -> DeckStatus {
        self.controller.status().decks[deck]
    }
}

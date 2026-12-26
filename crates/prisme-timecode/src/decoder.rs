//! The decoder: ties conditioning, level monitoring, crossings, speed and position
//! together, one stereo frame at a time.

use crate::conditioning::{Conditioned, Conditioner};
use crate::crossings::{QuadrantGuard, Verdict, ZeroCrossing};
use crate::format::{Channel, SequenceTable, TimecodeFormat};
use crate::level::LevelMonitor;
use crate::position::PositionTracker;
use crate::speed::SpeedEstimator;
use serde::Serialize;
use std::f64::consts::{FRAC_PI_2, PI, TAU};

/// How long a loss of signal is treated as a needle bounce (speed held), in seconds.
const BOUNCE_HOLD_S: f64 = 0.012;
/// Time constant of the fade to zero after that (s).
const STOP_TAU_S: f64 = 0.003;
/// The slow-down rule is suspended this long after dust or a level jump (s).
const QUIET_AFTER_DIRT_S: f64 = 0.004;
/// A bounce ends when coherent crossings agree with the held speed within this ratio.
const BOUNCE_RELEASE_RATIO: f64 = 0.25;
/// The phase is unwrapped across a gap in the signal only while the record turned less
/// than half a cycle: past this (in cycles), the position is dropped.
const MAX_UNTRACKED_CYCLES: f64 = 0.4;
/// The two channels in quadrature, each scaled to its envelope, lie on the unit circle:
/// well inside it the signal is collapsing (the needle leaving the groove) and its phase
/// says nothing of the record.
const MIN_QUADRATURE: f64 = 0.25;

/// Decoder settings.
#[derive(Debug, Clone, Copy)]
pub struct DecoderConfig {
    pub format: &'static TimecodeFormat,
    pub sample_rate: u32,
    /// Set when the turntable's left and right cables are swapped.
    pub swap_channels: bool,
}

/// What the decoder hears.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum SignalState {
    /// No usable signal: needle up, record stopped, nothing connected.
    None,
    /// Signal lost for a moment while playing (needle bounce): the speed is held.
    Bounce,
    /// A clean timecode signal.
    Ok,
}

/// Snapshot of the decoder output.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DecoderStatus {
    /// Speed relative to 33 1/3 rpm (negative = backwards).
    pub speed: f64,
    /// Absolute position on the record, in milliseconds at nominal speed, once locked.
    pub position_ms: Option<f64>,
    pub signal: SignalState,
    /// Level of the carrier (envelope of the secondary channel, full scale = 1.0).
    pub level: f64,
}

/// The negative lobe of the primary being crossed, which carries one bit.
#[derive(Default)]
struct Lobe {
    level_sum: f64,
    samples: u32,
    /// Quadrant where the secondary crossed zero inside the lobe: its centre.
    centre: Option<i64>,
}

/// Timecode vinyl decoder. Feed it the turntable signal with [`TimecodeDecoder::process`]
/// and read [`TimecodeDecoder::status`] whenever needed. Real-time safe once built.
pub struct TimecodeDecoder {
    format: &'static TimecodeFormat,
    sample_rate: f64,
    primary_is_left: bool,
    /// -1 for the records whose bits ride the primary's positive lobes: turned over, they read
    /// as the others.
    polarity: f64,
    stop_decay: f64,

    conditioner: Conditioner,
    level: LevelMonitor,
    crossings: [ZeroCrossing; 2],
    guard: QuadrantGuard,
    speed: SpeedEstimator,
    position: PositionTracker,

    lobe: Lobe,
    n: u64,
    last_theta: f64,
    phase: f64,
    lost_samples: u64,
    /// Cycles the record may have turned since the phase was last followed.
    untracked_cycles: f64,
    last_dirt: f64,
    signal: SignalState,
}

impl TimecodeDecoder {
    /// Builds a decoder. This allocates the shared lookup table on first use, so do it
    /// outside the audio thread.
    pub fn new(config: DecoderConfig) -> Self {
        let format = config.format;
        let sample_rate = config.sample_rate as f64;
        let primary_is_left = (format.primary == Channel::Left) != config.swap_channels;
        Self {
            format,
            sample_rate,
            primary_is_left,
            polarity: if format.bits_on_positive { -1.0 } else { 1.0 },
            stop_decay: (-1.0 / (STOP_TAU_S * sample_rate)).exp(),
            conditioner: Conditioner::new(sample_rate),
            level: LevelMonitor::new(sample_rate),
            crossings: [ZeroCrossing::default(); 2],
            guard: QuadrantGuard::default(),
            speed: SpeedEstimator::new(sample_rate, format.resolution),
            position: PositionTracker::new(format, SequenceTable::for_format(format)),
            lobe: Lobe::default(),
            n: 0,
            last_theta: 0.0,
            phase: 0.0,
            lost_samples: 0,
            untracked_cycles: 0.0,
            last_dirt: f64::NEG_INFINITY,
            signal: SignalState::None,
        }
    }

    pub fn format(&self) -> &'static TimecodeFormat {
        self.format
    }

    /// Feeds interleaved stereo samples (left, right), full scale = 1.0.
    pub fn process(&mut self, stereo: &[f32]) {
        for frame in stereo.chunks_exact(2) {
            let (left, right) = (frame[0] as f64 * self.polarity, frame[1] as f64 * self.polarity);
            if self.primary_is_left {
                self.process_frame(left, right);
            } else {
                self.process_frame(right, left);
            }
        }
    }

    /// Speed relative to 33 1/3 rpm (negative = backwards).
    pub fn speed(&self) -> f64 {
        self.speed.speed()
    }

    /// Absolute position on the record in milliseconds (at nominal speed), once locked.
    pub fn position_ms(&self) -> Option<f64> {
        self.position.position_cycles(self.phase).map(|c| c * self.format.cycle_ms())
    }

    pub fn status(&self) -> DecoderStatus {
        DecoderStatus {
            speed: self.speed(),
            position_ms: self.position_ms(),
            signal: self.signal,
            level: self.level.amplitude(),
        }
    }

    /// A sample whose phase is not followed: once the record may have turned too far
    /// meanwhile, the position is lost.
    fn untracked(&mut self) {
        let cycles_per_sample = 1000.0 / (self.format.cycle_ms() * self.sample_rate);
        self.untracked_cycles += self.speed.speed().abs() * cycles_per_sample;
        if self.untracked_cycles > MAX_UNTRACKED_CYCLES {
            self.position.unlock();
        }
    }

    fn process_frame(&mut self, p_in: f64, s_in: f64) {
        self.n += 1;
        let n = self.n;
        let t = n as f64;

        let carrier_hz = self.speed.speed().abs() * self.format.resolution;
        let (p, s, whole, amp_p, amp_s) = match self.conditioner.process(p_in, s_in, carrier_hz) {
            Conditioned::Click => {
                self.last_dirt = t;
                self.untracked();
                return;
            }
            Conditioned::NoSignal => {
                self.untracked();
                self.lost_samples += 1;
                if self.lost_samples as f64 > BOUNCE_HOLD_S * self.sample_rate {
                    self.speed.fade(self.stop_decay);
                    self.signal = SignalState::None;
                } else {
                    self.signal = SignalState::Bounce;
                }
                return;
            }
            Conditioned::Clean { p, s, whole, amp_p, amp_s, suspicious } => {
                if suspicious {
                    self.last_dirt = t;
                }
                (p, s, whole, amp_p, amp_s)
            }
        };
        self.lost_samples = 0;

        let steady = !self.speed.is_fast(n);
        let magnitude = p.hypot(s);
        let bouncing = self.level.update(magnitude, whole, amp_s, self.speed.speed(), steady, t);
        if self.level.bounce_expired(t, BOUNCE_HOLD_S) {
            // too long for a bounce: the record stopped, and moves again from there
            self.speed.fade(self.stop_decay);
            self.level.release();
        }
        if bouncing {
            self.conditioner.forget_bass();
        }
        self.signal = if bouncing { SignalState::Bounce } else { SignalState::Ok };

        // unwrapped carrier phase, forward positive
        let (p_unit, s_unit) = (p / amp_p, s / amp_s);
        let theta = p_unit.atan2(s_unit);
        let mut d = theta - self.last_theta;
        if d > PI {
            d -= TAU;
        } else if d < -PI {
            d += TAU;
        }
        self.last_theta = theta;
        self.phase += d * self.format.phase_sign;
        if p_unit.hypot(s_unit) < MIN_QUADRATURE {
            self.untracked();
        } else {
            self.untracked_cycles = 0.0;
        }

        if !self.crossings[0].is_high() {
            // both channels carry the bits
            self.lobe.level_sum += magnitude;
            self.lobe.samples += 1;
        }

        for (channel, value, amplitude) in [(0usize, p, amp_p), (1usize, s, amp_s)] {
            let Some(crossing_t) = self.crossings[channel].update(value, amplitude, t) else {
                continue;
            };
            let primary_low = !self.crossings[0].is_high();
            if channel == 0 && primary_low {
                self.lobe = Lobe::default();
            }
            let quadrant = (self.phase / FRAC_PI_2).round() as i64;
            match self.guard.check(channel, quadrant, self.speed.speed()) {
                Verdict::Reject => {
                    self.last_dirt = t;
                    continue;
                }
                Verdict::AcceptReversal => self.speed.enter_fast(n),
                Verdict::Accept | Verdict::First => {}
            }
            if let Some(raw) =
                self.speed.on_crossing(crossing_t, quadrant, n, self.level.max_plausible_speed())
            {
                // quiet but coherent crossings: the record is still turning
                let held = self.speed.speed();
                if self.level.is_bouncing() && (raw - held).abs() < BOUNCE_RELEASE_RATIO * held.abs() {
                    self.level.release();
                }
            }
            if channel == 1 && primary_low {
                self.lobe.centre = Some(quadrant);
            } else if channel == 0 && !primary_low {
                self.end_lobe(quadrant);
            }
        }

        if !bouncing && t - self.last_dirt > QUIET_AFTER_DIRT_S * self.sample_rate {
            self.speed.decay(t, n);
        }
        self.speed.smooth(n);
    }

    /// The primary rose at `quadrant`: the bit of the lobe it left can be read.
    fn end_lobe(&mut self, quadrant: i64) {
        let lobe = std::mem::take(&mut self.lobe);
        if let Some(centre) = lobe.centre.filter(|_| lobe.samples > 0) {
            let level = lobe.level_sum / lobe.samples as f64;
            self.position.on_lobe(level, centre as f64 * FRAC_PI_2, quadrant > centre);
        }
    }

    /// True once the absolute position is known.
    pub fn is_locked(&self) -> bool {
        self.position.is_locked()
    }
}

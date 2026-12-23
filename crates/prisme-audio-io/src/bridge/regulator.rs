//! Keeps a ring half way between running dry and running over: how much faster than it comes
//! the ring is read, from how far it is from its level.
//!
//! Two clocks differ by a steady few parts in a hundred thousand, so the ring fills or empties at
//! a steady rate, and the ratio that stops it is the difference of the clocks. A proportional
//! and integral controller finds it: the integral is the difference it has learned, and the
//! proportional part brings the level back to where it should be.

/// How long the level it is told is averaged over (s): what one burst of the other side
/// puts in and the jitter of the callbacks do not matter to the ratio.
const LEVEL_SECONDS: f32 = 1.0;
/// How long the ratio takes to follow what the controller asks for (s).
const RATIO_SECONDS: f32 = 0.5;
/// How fast the level is brought back, in radians per second: the loop settles in a few tens
/// of seconds, the ratio never moves faster than a pitch change nobody hears.
const NATURAL_FREQUENCY: f32 = 0.12;
const DAMPING: f32 = 1.0;
/// The most two clocks are taken to differ by (ratio): 0.3 %.
const MAX_DRIFT: f32 = 3e-3;
/// The fastest the ratio changes (per second): 100 ppm.
const MAX_SLEW: f32 = 1e-4;
/// A longer wait between two updates is a stall, not time passing in the loop.
const LONGEST_STEP: f32 = 0.25;

#[derive(Debug, Clone)]
pub(crate) struct Regulator {
    proportional: f32,
    integral_gain: f32,
    /// The level's distance from where it should be, averaged (frames).
    level: f32,
    /// What the clocks differ by, as far as learned.
    drift: f32,
    /// What the ratio differs from one by now.
    applied: f32,
}

impl Regulator {
    /// For a ring read and written at about `sample_rate` frames per second: the level moves at
    /// that many frames per second for a ratio one off, which sets the gains.
    pub(crate) fn new(sample_rate: f32) -> Self {
        Self {
            proportional: 2.0 * DAMPING * NATURAL_FREQUENCY / sample_rate,
            integral_gain: NATURAL_FREQUENCY * NATURAL_FREQUENCY / sample_rate,
            level: 0.0,
            drift: 0.0,
            applied: 0.0,
        }
    }

    /// Forgets where the level was, keeps what it learned of the clocks: the level starts over,
    /// the clocks have not changed.
    pub(crate) fn restart(&mut self) {
        self.level = 0.0;
        self.applied = self.drift;
    }

    /// How far the clocks are taken to differ.
    pub(crate) fn drift(&self) -> f32 {
        self.drift
    }

    /// What the ratio should differ from one by, `elapsed` seconds after the last time, the ring
    /// being `error` frames fuller than it should.
    pub(crate) fn update(&mut self, error: f32, elapsed: f32) -> f32 {
        if !(elapsed > 0.0 && elapsed <= LONGEST_STEP && error.is_finite()) {
            return self.applied;
        }
        self.level += (error - self.level) * (1.0 - (-elapsed / LEVEL_SECONDS).exp());
        self.drift = (self.drift + self.integral_gain * self.level * elapsed).clamp(-MAX_DRIFT, MAX_DRIFT);
        let asked = self.proportional * self.level + self.drift;
        let step = (asked - self.applied) * (1.0 - (-elapsed / RATIO_SECONDS).exp());
        let limit = MAX_SLEW * elapsed;
        self.applied += step.clamp(-limit, limit);
        self.applied
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A ring of which `clocks` frames per second more come than are read at a ratio of one,
    /// the level seen with `noise` frames of error (a sawtooth, as bursts make): the ring's level
    /// error and the ratio after `seconds`, and the worst level error on the way.
    fn run(clocks: f32, noise: f32, seconds: f32) -> (f32, f32, f32) {
        let rate = 48_000.0;
        let mut regulator = Regulator::new(rate);
        let step = 0.01;
        let (mut level, mut ratio, mut worst) = (0.0f32, 0.0f32, 0.0f32);
        let mut seen = 0.0;
        for n in 0..(seconds / step) as usize {
            // frames in per second more than out, whatever the ratio is already
            level += rate * (clocks - ratio) * step;
            let sawtooth = noise * (((n * 37) % 100) as f32 / 100.0 - 0.5);
            ratio = regulator.update(level + sawtooth, step);
            worst = worst.max(level.abs());
            seen = level;
        }
        (seen, ratio, worst)
    }

    #[test]
    fn it_learns_the_difference_of_the_clocks() {
        for ppm in [-300.0f32, -100.0, 0.0, 40.0, 100.0, 300.0] {
            let clocks = ppm * 1e-6;
            let (level, ratio, worst) = run(clocks, 0.0, 240.0);
            assert!((ratio - clocks).abs() < 3e-6, "{ppm} ppm: ratio {ratio}");
            assert!(level.abs() < 3.0, "{ppm} ppm: level {level}");
            assert!(worst < 120.0, "{ppm} ppm: worst {worst}");
        }
    }

    #[test]
    fn a_level_read_with_the_noise_of_bursts_barely_moves_the_ratio() {
        let (_, ratio, _) = run(100e-6, 480.0, 600.0);
        assert!((ratio - 100e-6).abs() < 20e-6, "ratio {ratio}");
    }

    #[test]
    fn a_stall_is_not_time_passing() {
        let mut regulator = Regulator::new(48_000.0);
        regulator.update(100.0, 0.01);
        let before = regulator.clone();
        regulator.update(5_000.0, 3.0);
        assert_eq!(regulator.drift(), before.drift());
        assert_eq!(regulator.applied, before.applied);
    }

    #[test]
    fn restarting_keeps_the_drift_and_forgets_the_level() {
        let mut regulator = Regulator::new(48_000.0);
        for _ in 0..20_000 {
            regulator.update(40.0, 0.01);
        }
        let learned = regulator.drift();
        assert!(learned > 1e-5);
        regulator.restart();
        assert_eq!(regulator.drift(), learned);
        assert_eq!(regulator.level, 0.0);
        assert_eq!(regulator.applied, learned);
    }
}

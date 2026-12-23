//! Simulated clocks for the tests of the bridge, and of what is built on it.

use super::kernel::bessel_i0;
use std::collections::VecDeque;
use std::f64::consts::TAU;

/// The rate the simulated devices run at, nominally.
pub(crate) const RATE: u32 = 48_000;

/// A small deterministic noise, from -1 up to 1.
pub(crate) struct Noise(pub(crate) u64);

impl Noise {
    pub(crate) fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 11) as f64 / (1u64 << 52) as f64 - 1.0
    }

    /// Whether what happens once in `times` happens now.
    fn once_in(&mut self, times: f64) -> bool {
        (self.next() + 1.0) * 0.5 * times < 1.0
    }
}

/// What Windows' shared devices do now and then beside calling on time, as seen on virtual cables
/// (each as often as the worst of them does it).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Habit {
    /// An output: a call does not come, and what it would have asked for is added to another in the
    /// 180 ms after it. As it starts it fills its buffer: with more than two periods, then, a call
    /// late, with two, twice.
    Skips,
    /// An input: two calls come at once, the second a period early, or, once in forty times, the
    /// first a period late.
    Pairs,
}

/// The instants a device calls back at, and how many frames each call is for: `sizes`, in turn,
/// on a clock that runs `ppm` fast; now and then one call late.
pub(crate) struct Beat {
    sizes: Vec<usize>,
    rate: f64,
    phase: f64,
    jitter: f64,
    /// Every this many calls, one comes this late (s).
    spike: Option<(usize, f64)>,
    calls: usize,
    frames: u64,
    noise: Noise,
    /// The instant of the next call on time.
    due: f64,
    habit: Option<Habit>,
    chance: Noise,
    /// The calls to come, and what one of them is to ask for once so many have come.
    coming: VecDeque<(f64, usize)>,
    owed: Option<(usize, usize)>,
    /// The instant of the next call.
    pub(crate) next: f64,
}

impl Beat {
    pub(crate) fn new(
        rate: u32,
        sizes: &[usize],
        ppm: f64,
        jitter: f64,
        spike: Option<(usize, f64)>,
        phase: f64,
        seed: u64,
    ) -> Self {
        let rate = f64::from(rate) * (1.0 + ppm * 1e-6);
        let mut beat = Self {
            sizes: sizes.to_vec(),
            rate,
            phase,
            jitter,
            spike,
            calls: 0,
            frames: 0,
            noise: Noise(seed),
            due: 0.0,
            habit: None,
            chance: Noise(seed + 1000),
            coming: VecDeque::new(),
            owed: None,
            next: 0.0,
        };
        beat.on_time();
        beat.come();
        beat
    }

    /// The same device, with a habit.
    pub(crate) fn with(mut self, habit: Option<Habit>) -> Self {
        self.habit = habit;
        if habit == Some(Habit::Skips) {
            self.coming[0].1 = self.coming[0].1 * 11 / 5;
            self.on_time();
            for _ in 0..2 {
                let (at, size) = self.on_time();
                self.coming.push_back((at, 2 * size));
            }
        }
        self
    }

    /// The instant of the next call and its size; the one after is then the next.
    pub(crate) fn pop(&mut self) -> (f64, usize) {
        let call = self.coming.pop_front().expect("one is always to come");
        self.come();
        call
    }

    /// Sees to it that a call is to come.
    fn come(&mut self) {
        while self.coming.is_empty() {
            let (at, size) = self.on_time();
            match (self.habit, self.owed) {
                (Some(Habit::Skips), None) if self.chance.once_in(50.0) => {
                    let most = 0.18 * self.rate / size as f64;
                    self.owed = Some((((self.chance.next() + 1.0) * 0.5 * most) as usize, size));
                }
                (Some(Habit::Skips), Some((0, owed))) => {
                    self.coming.push_back((at, size + owed));
                    self.owed = None;
                }
                (Some(Habit::Skips), Some((calls, owed))) => {
                    self.coming.push_back((at, size));
                    self.owed = Some((calls - 1, owed));
                }
                (Some(Habit::Pairs), _) if self.chance.once_in(12.0) => {
                    let (next, next_size) = self.on_time();
                    let at = if self.chance.once_in(40.0) { next } else { at };
                    self.coming.extend([(at, size), (at, next_size)]);
                }
                _ => self.coming.push_back((at, size)),
            }
        }
        self.next = self.coming[0].0;
    }

    /// The next call, were they all on time but for the jitter.
    fn on_time(&mut self) -> (f64, usize) {
        let at = self.due;
        let size = self.sizes[self.calls % self.sizes.len()];
        self.frames += size as u64;
        self.calls += 1;
        let late =
            self.spike.map_or(0.0, |(every, by)| if self.calls.is_multiple_of(every) { by } else { 0.0 });
        self.due = self.phase + self.frames as f64 / self.rate + self.jitter * self.noise.next() + late;
        (at, size)
    }
}

/// The window's shape: what a tone leaves outside its own bins is below -150 dB.
const BETA: f64 = 22.0;
/// The bins a tone takes on each side of its own.
const LOBE: i64 = 8;

/// The energy outside the tone's own bins against the energy in them, in dB, of a Kaiser windowed
/// stretch: what is not the tone, from the harmonics to the clicks.
pub(crate) fn distortion_db(samples: &[f32], cycles_per_frame: f64) -> f64 {
    let n = samples.len();
    let (middle, height) = ((n - 1) as f64 / 2.0, bessel_i0(BETA));
    let windowed: Vec<f64> = samples
        .iter()
        .enumerate()
        .map(|(i, &s)| {
            let x = i as f64 / middle - 1.0;
            f64::from(s) * bessel_i0(BETA * (1.0 - x * x).max(0.0).sqrt()) / height
        })
        .collect();
    // Parseval: the energy of all the bins, from that of the samples
    let total = windowed.iter().map(|s| s * s).sum::<f64>() * n as f64;
    let centre = (cycles_per_frame * n as f64).round() as i64;
    let mut tone = 0.0;
    for bin in centre - LOBE..=centre + LOBE {
        let (mut re, mut im) = (0.0, 0.0);
        for (i, s) in windowed.iter().enumerate() {
            let angle = -TAU * bin as f64 * i as f64 / n as f64;
            re += s * angle.cos();
            im += s * angle.sin();
        }
        tone += re * re + im * im;
    }
    // a real signal has the same energy at the mirrored bins
    let tone = 2.0 * tone;
    // no less can be told of what is left than the rounding of the sums
    10.0 * ((total - tone).max(1e-15 * total) / tone).log10()
}

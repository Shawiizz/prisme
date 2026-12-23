//! Simulated clocks for the tests of the bridge, and of what is built on it.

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
            next: 0.0,
        };
        beat.pop();
        beat
    }

    /// The instant of the next call and its size; the one after is then the next.
    pub(crate) fn pop(&mut self) -> (f64, usize) {
        let at = self.next;
        let size = self.sizes[self.calls % self.sizes.len()];
        self.frames += size as u64;
        self.calls += 1;
        let late =
            self.spike.map_or(0.0, |(every, by)| if self.calls.is_multiple_of(every) { by } else { 0.0 });
        self.next = self.phase + self.frames as f64 / self.rate + self.jitter * self.noise.next() + late;
        (at, size)
    }
}

/// The energy outside the tone's own bins against the energy in them, in dB, of a Blackman-Harris
/// windowed stretch: what is not the tone, from the harmonics to the clicks.
pub(crate) fn distortion_db(samples: &[f32], cycles_per_frame: f64) -> f64 {
    let n = samples.len();
    let windowed: Vec<f64> = samples
        .iter()
        .enumerate()
        .map(|(i, &s)| {
            let a = TAU * i as f64 / (n - 1) as f64;
            let w = 0.358_75 - 0.488_29 * a.cos() + 0.141_28 * (2.0 * a).cos() - 0.011_68 * (3.0 * a).cos();
            f64::from(s) * w
        })
        .collect();
    // Parseval: the energy of all the bins, from that of the samples
    let total = windowed.iter().map(|s| s * s).sum::<f64>() * n as f64;
    let centre = (cycles_per_frame * n as f64).round() as i64;
    let mut tone = 0.0;
    for bin in centre - 6..=centre + 6 {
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
    10.0 * ((total - tone).max(1e-30) / tone).log10()
}

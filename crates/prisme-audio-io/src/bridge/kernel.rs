//! The filter that reads a stream between two of its frames: a Kaiser windowed sinc, tabulated
//! at places between frames, the weights of the places in between interpolated linearly.
//!
//! Between two equal rates it lets the whole band through. Between two others it cuts at half the
//! lower one: what is above would come back folded into the band where fewer frames are read
//! than written, and mirrored above it where more are.

use std::f64::consts::{PI, TAU};
use std::sync::{Arc, OnceLock};

/// Frames the filter spans between two equal rates.
pub(crate) const TAPS: usize = 32;
/// Frames of the lower rate it spans between two others: its cut is steep enough to leave the
/// band flat to nine tenths of what the lower rate carries.
const CONVERTING_TAPS: f64 = 96.0;
/// Places it is tabulated at from one frame of the lower rate to the next.
const PLACES: usize = 256;
/// The window's shape: wider means less error within the band, and less band.
const BETA: f64 = 9.0;

pub(crate) struct Kernel {
    /// Frames it spans, a multiple of four.
    taps: usize,
    places: usize,
    /// `places + 1` rows of `taps` weights, the last for the next frame itself.
    rows: Box<[f32]>,
}

impl Kernel {
    /// The filter that reads what comes at `written` frames per second at `read`: its table is
    /// made here, not on an audio thread.
    pub(crate) fn between(written: u32, read: u32) -> Arc<Kernel> {
        if written == read {
            return Self::shared();
        }
        // frames written for one of the lower rate
        let stretch = (f64::from(written) / f64::from(read)).max(1.0);
        let taps = ((CONVERTING_TAPS * stretch).ceil() as usize).next_multiple_of(4);
        let places = (PLACES as f64 / stretch).ceil() as usize;
        // from the middle of its slope to where nothing passes: half the window's main lobe
        let slope = BETA.hypot(PI) / (PI * taps as f64);
        Arc::new(Self::new(taps, places, 0.5 / stretch - slope))
    }

    /// The one between equal rates, made on first use.
    fn shared() -> Arc<Kernel> {
        static EQUAL: OnceLock<Arc<Kernel>> = OnceLock::new();
        EQUAL.get_or_init(|| Arc::new(Self::new(TAPS, PLACES, 0.5))).clone()
    }

    /// A filter of `taps` frames that lets half through at `cutoff` cycles per frame.
    fn new(taps: usize, places: usize, cutoff: f64) -> Self {
        let mut rows = Vec::with_capacity((places + 1) * taps);
        let before = (taps / 2 - 1) as f64;
        for place in 0..=places {
            let fraction = place as f64 / places as f64;
            let row: Vec<f64> =
                (0..taps).map(|tap| weight(tap as f64 - before - fraction, taps, cutoff)).collect();
            // a constant must come out as it went in, whatever the place
            let sum: f64 = row.iter().sum();
            rows.extend(row.iter().map(|w| (w / sum) as f32));
        }
        Self { taps, places, rows: rows.into() }
    }

    pub(crate) fn taps(&self) -> usize {
        self.taps
    }

    /// Frames it takes from before the one it reads after.
    pub(crate) fn before(&self) -> usize {
        self.taps / 2 - 1
    }

    /// Frames it takes from after the one it reads after.
    pub(crate) fn after(&self) -> usize {
        self.taps / 2
    }

    /// The weights of the frames around `fraction` (0 up to 1) of the way from one frame to the
    /// next, one for each of `into`: the first is for the frame `before` frames before the one it
    /// starts from.
    #[inline]
    pub(crate) fn weights(&self, fraction: f32, into: &mut [f32]) {
        let at = fraction * self.places as f32;
        let place = (at as usize).min(self.places - 1);
        let between = at - place as f32;
        let low = &self.rows[place * self.taps..][..self.taps];
        let high = &self.rows[(place + 1) * self.taps..][..self.taps];
        for ((weight, &a), &b) in into.iter_mut().zip(low).zip(high) {
            *weight = a + (b - a) * between;
        }
    }
}

/// The weight of a frame `distance` frames from where a filter of `taps` frames reads.
fn weight(distance: f64, taps: usize, cutoff: f64) -> f64 {
    let reach = (taps / 2) as f64;
    if distance.abs() >= reach {
        return 0.0;
    }
    let sinc = if distance.abs() < 1e-12 {
        1.0
    } else {
        let x = TAU * cutoff * distance;
        x.sin() / x
    };
    let shape = distance / reach;
    sinc * bessel_i0(BETA * (1.0 - shape * shape).sqrt()) / bessel_i0(BETA)
}

/// The modified Bessel function of the first kind, order zero, by its series.
pub(super) fn bessel_i0(x: f64) -> f64 {
    let quarter = x * x / 4.0;
    let (mut term, mut sum) = (1.0, 1.0);
    for k in 1..64 {
        term *= quarter / f64::from(k * k);
        sum += term;
        if term < sum * 1e-17 {
            break;
        }
    }
    sum
}

#[cfg(test)]
mod tests {
    use super::*;

    const BEFORE: usize = TAPS / 2 - 1;

    /// How far, relative to a unit tone of `cycles` per frame, the filter's reading at `fraction`
    /// is from the tone's value there, worst over a stretch of phases.
    fn error_at(cycles: f64, fraction: f64) -> f64 {
        let kernel = Kernel::shared();
        let mut weights = [0.0f32; TAPS];
        kernel.weights(fraction as f32, &mut weights);
        let tau = std::f64::consts::TAU;
        (0..16)
            .map(|phase| {
                let at = |frame: f64| (tau * cycles * frame + f64::from(phase)).sin();
                let read: f64 = weights
                    .iter()
                    .enumerate()
                    .map(|(tap, &w)| f64::from(w) * at(tap as f64 - BEFORE as f64))
                    .sum();
                (read - at(fraction)).abs()
            })
            .fold(0.0, f64::max)
    }

    fn worst_db(cycles: f64) -> f64 {
        // places on the table and halfway between them, where interpolating the weights is worst
        let worst = (0..2 * PLACES)
            .map(|n| error_at(cycles, (f64::from(n as u32) + 0.5) / (2.0 * PLACES as f64)))
            .fold(0.0, f64::max);
        20.0 * worst.log10()
    }

    #[test]
    fn every_row_leaves_a_constant_as_it_found_it() {
        let kernel = Kernel::shared();
        let mut weights = [0.0f32; TAPS];
        for n in 0..=100 {
            kernel.weights(n as f32 / 100.0 * 0.999_9, &mut weights);
            let sum: f32 = weights.iter().sum();
            assert!((sum - 1.0).abs() < 1e-6, "{sum} at {n}");
        }
    }

    #[test]
    fn a_frame_itself_is_read_back_exactly() {
        let mut weights = [0.0f32; TAPS];
        Kernel::shared().weights(0.0, &mut weights);
        for (tap, &w) in weights.iter().enumerate() {
            let expected = if tap == BEFORE { 1.0 } else { 0.0 };
            assert!((w - expected).abs() < 1e-9, "tap {tap}: {w}");
        }
    }

    #[test]
    fn a_tone_is_read_between_its_frames_to_within_the_noise_of_a_sixteen_bit_card() {
        // 1, 4.8, 9.6, 16 and 19.2 kHz at 48 kHz
        for cycles in [0.02, 0.1, 0.2, 1.0 / 3.0, 0.4] {
            let db = worst_db(cycles);
            println!("{cycles:.3} cycles per frame: {db:.1} dB");
            assert!(db < -90.0, "{cycles}: {db} dB");
        }
    }

    /// What a filter makes of a tone of `cycles` per frame written: how loud it is read, and how
    /// loud at worst what is read beside it, over the places between two frames.
    fn response(kernel: &Kernel, cycles: f64) -> (f64, f64) {
        let places = 2 * kernel.places;
        let mut weights = vec![0.0f32; kernel.taps()];
        let read: Vec<(f64, f64)> = (0..places)
            .map(|n| {
                let fraction = (n as f64 + 0.5) / places as f64;
                kernel.weights(fraction as f32, &mut weights);
                // the tone where it is read, turned back to where it would be without the filter
                weights.iter().enumerate().fold((0.0, 0.0), |(re, im), (tap, &w)| {
                    let distance = tap as f64 - kernel.before() as f64 - fraction;
                    let (sin, cos) = (TAU * cycles * distance).sin_cos();
                    (re + f64::from(w) * cos, im + f64::from(w) * sin)
                })
            })
            .collect();
        let mean = |part: fn(&(f64, f64)) -> f64| read.iter().map(part).sum::<f64>() / places as f64;
        let (re, im) = (mean(|r| r.0), mean(|r| r.1));
        (re.hypot(im), read.iter().map(|r| (r.0 - re).hypot(r.1 - im)).fold(0.0, f64::max))
    }

    fn db(level: f64) -> f64 {
        20.0 * level.log10()
    }

    #[test]
    fn what_the_lower_of_two_rates_carries_is_flat_and_has_no_mirror() {
        for (written, read) in [
            (48_000, 44_100),
            (44_100, 48_000),
            (96_000, 48_000),
            (48_000, 96_000),
            (192_000, 48_000),
            (44_100, 96_000),
            (16_000, 48_000),
        ] {
            let kernel = Kernel::between(written, read);
            let half = f64::from(written.min(read)) / 2.0;
            let (mut ripple, mut beside) = (0.0f64, f64::MIN);
            for n in 0..=88 {
                let (level, other) = response(&kernel, half * f64::from(n) / 100.0 / f64::from(written));
                (ripple, beside) = (ripple.max(db(level).abs()), beside.max(db(other)));
            }
            println!(
                "{written} -> {read}: {} taps, flat within {ripple:.4} dB to {:.0} Hz, mirrors at {beside:.1} dB",
                kernel.taps(),
                half * 0.88
            );
            assert!(ripple < 0.05, "{written} -> {read}: {ripple} dB");
            assert!(beside < -88.0, "{written} -> {read}: {beside} dB");
        }
    }

    #[test]
    fn what_a_lower_rate_cannot_carry_is_gone_from_its_half_on() {
        for (written, read) in
            [(48_000, 44_100), (96_000, 48_000), (192_000, 48_000), (192_000, 44_100), (48_000, 16_000)]
        {
            let kernel = Kernel::between(written, read);
            let (half, most) = (f64::from(read) / 2.0, f64::from(written) / 2.0);
            let left = (0..=200)
                .map(|n| {
                    let hertz = half + (most - half) * f64::from(n) / 200.0;
                    let (level, other) = response(&kernel, hertz / f64::from(written));
                    db(level + other)
                })
                .fold(f64::MIN, f64::max);
            println!("{written} -> {read}: from {half} Hz up, {left:.1} dB");
            assert!(left < -85.0, "{written} -> {read}: {left} dB");
        }
    }
}

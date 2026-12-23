//! The filter that reads a stream between two of its frames: a Kaiser windowed sinc, tabulated
//! at 256 places between frames, the weights of the places in between interpolated linearly.

use std::sync::OnceLock;

/// Frames the filter spans.
pub(crate) const TAPS: usize = 32;
/// Frames it takes from before the one it reads after, and from after the next.
pub(crate) const BEFORE: usize = TAPS / 2 - 1;
pub(crate) const AFTER: usize = TAPS / 2;

const PLACES: usize = 256;
/// The window's shape: wider means less error within the band, and less band.
const BETA: f64 = 9.0;

pub(crate) struct Kernel {
    /// `PLACES + 1` rows of `TAPS` weights, the last for the next frame itself.
    rows: Box<[f32]>,
}

impl Kernel {
    /// The one table, made on first use: not on an audio thread.
    pub(crate) fn shared() -> &'static Kernel {
        static KERNEL: OnceLock<Kernel> = OnceLock::new();
        KERNEL.get_or_init(Kernel::new)
    }

    fn new() -> Self {
        let mut rows = Vec::with_capacity((PLACES + 1) * TAPS);
        for place in 0..=PLACES {
            let fraction = place as f64 / PLACES as f64;
            let row: Vec<f64> = (0..TAPS).map(|tap| weight(tap as f64 - BEFORE as f64 - fraction)).collect();
            // a constant must come out as it went in, whatever the place
            let sum: f64 = row.iter().sum();
            rows.extend(row.iter().map(|w| (w / sum) as f32));
        }
        Self { rows: rows.into() }
    }

    /// The weights of the `TAPS` frames around `fraction` (0 up to 1) of the way from one frame to
    /// the next: the first weight is for the frame `BEFORE` frames before the one it starts from.
    #[inline]
    pub(crate) fn weights(&self, fraction: f32, into: &mut [f32; TAPS]) {
        let at = fraction * PLACES as f32;
        let place = (at as usize).min(PLACES - 1);
        let between = at - place as f32;
        let low = &self.rows[place * TAPS..][..TAPS];
        let high = &self.rows[(place + 1) * TAPS..][..TAPS];
        for ((weight, &a), &b) in into.iter_mut().zip(low).zip(high) {
            *weight = a + (b - a) * between;
        }
    }
}

/// The weight of a frame `distance` frames from where the filter reads.
fn weight(distance: f64) -> f64 {
    let reach = (TAPS / 2) as f64;
    if distance.abs() >= reach {
        return 0.0;
    }
    let sinc = if distance.abs() < 1e-12 {
        1.0
    } else {
        let x = std::f64::consts::PI * distance;
        x.sin() / x
    };
    let shape = distance / reach;
    sinc * bessel_i0(BETA * (1.0 - shape * shape).sqrt()) / bessel_i0(BETA)
}

/// The modified Bessel function of the first kind, order zero, by its series.
fn bessel_i0(x: f64) -> f64 {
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
}

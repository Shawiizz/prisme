//! The waveform of each part of a separated track: its level slice by slice, on the scale of
//! [`crate::waveform::Waveform`], so that the parts are drawn within the track's own outline.

use crate::stem_activity::mean_squares;
use crate::waveform::WAVEFORM_SLICES_PER_S;
use prisme_media::TrackAudio;
use std::ops::Range;

/// The RMS level of each of `stems` along `track` over `slices`, then of the rest: a row of
/// levels per part, [`WAVEFORM_SLICES_PER_S`] a second, from 0 (silent) to 255 (full scale), as
/// linear as the waveform's. `None` unless the slices are all separated
/// ([`crate::stem_activity::covered_slices`]).
pub fn stem_waveform(
    track: &TrackAudio,
    stems: &[&TrackAudio],
    slices: Range<usize>,
) -> Option<Vec<Vec<u8>>> {
    let rows = mean_squares(track, stems, f64::from(WAVEFORM_SLICES_PER_S), slices)?;
    Some(rows.iter().map(|row| row.iter().map(|&power| level(power)).collect()).collect())
}

/// A mean square as a level from 0 to 255.
fn level(mean_square: f64) -> u8 {
    (mean_square.sqrt().min(1.0) * 255.0).round() as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 6_000;

    fn constant(seconds: f64, amplitude: f32) -> TrackAudio {
        let frames = (seconds * f64::from(RATE)) as usize;
        TrackAudio::from_interleaved(RATE, vec![amplitude; frames * 2])
    }

    fn sum(a: &TrackAudio, b: &TrackAudio) -> TrackAudio {
        TrackAudio::from_interleaved(
            RATE,
            (0..a.frames())
                .flat_map(|i| {
                    let (x, y) = (a.frame(i as isize), b.frame(i as isize));
                    [x.0 + y.0, x.1 + y.1]
                })
                .collect(),
        )
    }

    #[test]
    fn each_part_has_its_level_at_the_waveforms_resolution() {
        let (vocals, rest) = (constant(2.0, 0.5), constant(2.0, 0.25));
        let rows = stem_waveform(&sum(&vocals, &rest), &[&vocals], 0..2 * 150).unwrap();
        assert_eq!(rows.len(), 2);
        assert!(rows.iter().all(|row| row.len() == 2 * WAVEFORM_SLICES_PER_S as usize));
        assert!(rows[0].iter().all(|&v| v == 128), "{:?}", &rows[0][..4]);
        assert!(rows[1].iter().all(|&v| v == 64), "{:?}", &rows[1][..4]);
    }

    #[test]
    fn a_silent_part_is_zero_and_full_scale_is_the_top() {
        let (loud, quiet) = (constant(1.0, 1.0), constant(1.0, 0.0));
        let rows = stem_waveform(&sum(&loud, &quiet), &[&quiet], 0..150).unwrap();
        assert!(rows[0].iter().all(|&v| v == 0));
        assert!(rows[1].iter().all(|&v| v == 255));
    }

    #[test]
    fn a_stem_of_another_length_has_no_waveform() {
        assert!(stem_waveform(&constant(2.0, 0.5), &[&constant(1.0, 0.5)], 0..150).is_none());
    }
}

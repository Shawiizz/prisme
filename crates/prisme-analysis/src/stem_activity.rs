//! How present each part of a separated track is along it: the level of each stem, and of
//! what the stems leave (the track minus them), slice by slice, over the stretches of the
//! track that are separated so far.

use prisme_media::TrackAudio;
use std::ops::Range;

/// Levels per second of track.
pub const ACTIVITY_SLICES_PER_S: f64 = 4.0;
/// The quietest level told apart from silence (dBFS); 0 dBFS maps to 255.
const FLOOR_DB: f64 = -48.0;
/// Levels at or below this are another stem's bleed, not the part playing.
const BLEED: u8 = 80;
/// How far above the bleed a part shows fully.
const FULL_ABOVE: f64 = 150.0;

/// The frames of a slice of a track sampled at `sample_rate`, `slices_per_s` a second.
fn slice_frames(sample_rate: u32, slices_per_s: f64) -> usize {
    ((f64::from(sample_rate) / slices_per_s).round() as usize).max(1)
}

/// The slices of `track`, `slices_per_s` a second.
pub fn slice_count(track: &TrackAudio, slices_per_s: f64) -> usize {
    track.frames().div_ceil(slice_frames(track.sample_rate(), slices_per_s))
}

/// The ranges `a` and `b` share, both in order.
fn intersection(a: &[Range<usize>], b: &[Range<usize>]) -> Vec<Range<usize>> {
    let (mut shared, mut i, mut j) = (Vec::new(), 0, 0);
    while i < a.len() && j < b.len() {
        let (start, end) = (a[i].start.max(b[j].start), a[i].end.min(b[j].end));
        if start < end {
            shared.push(start..end);
        }
        if a[i].end < b[j].end {
            i += 1;
        } else {
            j += 1;
        }
    }
    shared
}

/// The ranges of slices (`slices_per_s` a second) of `track` that it and all of `stems` can be
/// read over, in order: what is separated so far. None unless every stem has the track's rate
/// and length.
pub fn covered_slices(track: &TrackAudio, stems: &[&TrackAudio], slices_per_s: f64) -> Vec<Range<usize>> {
    let frames = track.frames();
    if !stems.iter().all(|s| s.sample_rate() == track.sample_rate() && s.frames() == frames) {
        return Vec::new();
    }
    let slice = slice_frames(track.sample_rate(), slices_per_s);
    let total = frames.div_ceil(slice);
    let readable = stems
        .iter()
        .fold(track.readable_ranges(), |shared, stem| intersection(&shared, &stem.readable_ranges()));
    readable
        .into_iter()
        .filter_map(|frames_read| {
            let start = frames_read.start.div_ceil(slice);
            let end = if frames_read.end >= frames { total } else { frames_read.end / slice };
            (start < end).then_some(start..end)
        })
        .collect()
}

/// The level of each of `stems` along `track` over `slices`, then of the rest: a row of levels
/// from 0 (silent) to 255 (full scale) per part, [`ACTIVITY_SLICES_PER_S`] a second. `None`
/// unless the slices are all separated ([`covered_slices`]).
pub fn stem_activity(
    track: &TrackAudio,
    stems: &[&TrackAudio],
    slices: Range<usize>,
) -> Option<Vec<Vec<u8>>> {
    let rows = mean_squares(track, stems, ACTIVITY_SLICES_PER_S, slices)?;
    Some(rows.iter().map(|row| row.iter().map(|&power| level(power)).collect()).collect())
}

/// The mean square of each of `stems` along `track` over `slices`, then of the rest (the track
/// minus the stems), `slices_per_s` slices a second. `None` unless the slices are all
/// separated.
pub(crate) fn mean_squares(
    track: &TrackAudio,
    stems: &[&TrackAudio],
    slices_per_s: f64,
    slices: Range<usize>,
) -> Option<Vec<Vec<f64>>> {
    let covered = covered_slices(track, stems, slices_per_s);
    if !slices.is_empty() && !covered.iter().any(|r| r.start <= slices.start && slices.end <= r.end) {
        return None;
    }
    let frames = track.frames();
    let slice = slice_frames(track.sample_rate(), slices_per_s);
    let (track, stems): (_, Vec<_>) = (track.view(), stems.iter().map(|s| s.view()).collect());
    let mut rows = vec![Vec::with_capacity(slices.len()); stems.len() + 1];
    let mut power = vec![0.0f64; stems.len() + 1];
    for k in slices {
        power.fill(0.0);
        let (start, end) = (k * slice, ((k + 1) * slice).min(frames));
        for i in start..end {
            let (mut rest_l, mut rest_r) = track.frame(i as isize);
            for (stem, sum) in stems.iter().zip(&mut power) {
                let (l, r) = stem.frame(i as isize);
                *sum += f64::from(l * l + r * r);
                rest_l -= l;
                rest_r -= r;
            }
            power[stems.len()] += f64::from(rest_l * rest_l + rest_r * rest_r);
        }
        for (row, sum) in rows.iter_mut().zip(&power) {
            row.push(sum / (2 * (end - start)) as f64);
        }
    }
    Some(rows)
}

/// A mean square as a level from 0 to 255, on a dB scale.
fn level(mean_square: f64) -> u8 {
    let db = 10.0 * mean_square.max(1e-12).log10();
    ((db - FLOOR_DB) / -FLOOR_DB * 255.0).clamp(0.0, 255.0) as u8
}

/// How strongly a lane shows its part where it is at `level` (0 to 255), 0 to 255: not at all
/// at another stem's bleed, fully from `FULL_ABOVE` over it.
pub fn shown(level: u8) -> u8 {
    let above = f64::from(level.saturating_sub(BLEED));
    ((above / FULL_ABOVE).min(1.0) * 255.0).round() as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(rate: u32, seconds: f64, amplitude: impl Fn(f64) -> f32) -> TrackAudio {
        let frames = (seconds * f64::from(rate)) as usize;
        let samples = (0..frames)
            .flat_map(|i| {
                let t = i as f64 / f64::from(rate);
                let v = amplitude(t) * (2.0 * std::f64::consts::PI * 440.0 * t).sin() as f32;
                [v, v]
            })
            .collect();
        TrackAudio::from_interleaved(rate, samples)
    }

    fn sum(a: &TrackAudio, b: &TrackAudio) -> TrackAudio {
        TrackAudio::from_interleaved(
            a.sample_rate(),
            (0..a.frames())
                .flat_map(|i| {
                    let (x, y) = (a.frame(i as isize), b.frame(i as isize));
                    [x.0 + y.0, x.1 + y.1]
                })
                .collect(),
        )
    }

    #[test]
    fn each_part_shows_where_it_plays() {
        let rate = 8_000;
        // vocals in the second half only, the rest all along
        let vocals = track(rate, 4.0, |t| if t >= 2.0 { 0.5 } else { 0.0 });
        let rest = track(rate, 4.0, |_| 0.25);
        let mix = sum(&vocals, &rest);
        let rows = stem_activity(&mix, &[&vocals], 0..slice_count(&mix, ACTIVITY_SLICES_PER_S)).unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].len(), 16);
        assert!(rows[0][..8].iter().all(|&v| v == 0), "{:?}", rows[0]);
        assert!(rows[0][8..].iter().all(|&v| v > 150), "{:?}", rows[0]);
        assert!(rows[1].iter().all(|&v| v > 120), "{:?}", rows[1]);
    }

    #[test]
    fn a_stem_of_another_length_has_no_activity() {
        let mix = track(8_000, 2.0, |_| 0.5);
        let short = track(8_000, 1.0, |_| 0.5);
        assert!(covered_slices(&mix, &[&short], ACTIVITY_SLICES_PER_S).is_empty());
        assert!(stem_activity(&mix, &[&short], 0..8).is_none());
    }

    /// A stem being separated: its blocks published here and there.
    fn separating(of: &TrackAudio, from: impl IntoIterator<Item = Range<usize>>) -> TrackAudio {
        let stem = TrackAudio::pending(of.sample_rate(), of.frames());
        for range in from {
            let samples: Vec<f32> = range
                .clone()
                .flat_map(|i| {
                    let (l, r) = of.frame(i as isize);
                    [l, r]
                })
                .collect();
            stem.publish(range.start, &samples);
        }
        stem
    }

    #[test]
    fn the_slices_covered_are_those_every_stem_is_separated_over() {
        let rate = 8_192;
        let mix = track(rate, 4.0, |_| 0.5);
        // blocks of 1024 frames: the stem has seconds 1 to 2 and 3 to 4, the other 1.5 to 4
        let block = prisme_media::PENDING_BLOCK;
        let one = separating(&mix, [block * 8..block * 16, block * 24..block * 32]);
        let other = separating(&mix, std::iter::once(block * 12..block * 32));
        let slices = covered_slices(&mix, &[&one, &other], ACTIVITY_SLICES_PER_S);
        assert_eq!(slices, [6..8, 12..16]);
        assert_eq!(covered_slices(&mix, &[&one], ACTIVITY_SLICES_PER_S), [4..8, 12..16]);
    }

    #[test]
    fn activity_is_read_over_the_covered_slices_only() {
        let rate = 8_192;
        let mix = track(rate, 4.0, |_| 0.5);
        let block = prisme_media::PENDING_BLOCK;
        let stem = separating(&mix, std::iter::once(block * 8..block * 16));
        let rows = stem_activity(&mix, &[&stem], 4..8).unwrap();
        assert!(rows.iter().all(|row| row.len() == 4));
        assert!(stem_activity(&mix, &[&stem], 3..8).is_none(), "a slice not separated");
        assert!(stem_activity(&mix, &[&stem], 4..9).is_none());
    }

    #[test]
    fn a_lane_hides_the_bleed_and_shows_a_part_fully_well_above_it() {
        assert_eq!([shown(0), shown(80), shown(230), shown(255)], [0, 0, 255, 255]);
        assert_eq!(shown(155), 128);
    }
}

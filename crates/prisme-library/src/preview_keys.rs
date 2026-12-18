//! The key points of a track's preview: where it starts and where each press of the key
//! jumps to next, in time order, around again after the last.

use crate::cues::{Cue, CueSlot};

/// The most key points a track has.
const MAX_POINTS: usize = 6;
/// Of the main and hot cues, the first this many in time are kept.
const MAX_CUES: usize = 4;
/// Two key points are at least this far apart (s).
const MIN_GAP_S: f64 = 8.0;
/// A track with fewer key points than this is given the ones spread over its length.
const ENOUGH: usize = 4;
const SPREAD: [f64; 3] = [0.25, 0.5, 0.75];

#[derive(Debug, Clone, PartialEq)]
pub struct PreviewKeys {
    points: Vec<f64>,
    at: usize,
}

impl PreviewKeys {
    /// The key points of a track of `duration_s`, from its first beat if it has a grid, its
    /// cues and its marked intro and outro, then points spread over its length where these are
    /// too few. Starts at the first.
    pub fn of(duration_s: f64, first_beat_s: Option<f64>, cues: &[Cue]) -> Self {
        let mut points: Vec<f64> = Vec::with_capacity(MAX_POINTS);
        let wanted = first_beat_s
            .into_iter()
            .chain(cues_by_time(cues, |slot| matches!(slot, CueSlot::Main | CueSlot::Hot(_))).take(MAX_CUES))
            .chain(cues_by_time(cues, |slot| matches!(slot, CueSlot::Mark(_))));
        keep_apart(&mut points, wanted, duration_s);
        if points.len() < ENOUGH {
            keep_apart(&mut points, SPREAD.iter().map(|share| share * duration_s), duration_s);
        }
        points.sort_by(f64::total_cmp);
        if points.is_empty() {
            points.push(0.0);
        }
        Self { points, at: 0 }
    }

    /// The key point the preview is at (s).
    pub fn point_s(&self) -> f64 {
        self.points[self.at]
    }

    /// Its place among the key points, from 0.
    pub fn at(&self) -> usize {
        self.at
    }

    pub fn count(&self) -> usize {
        self.points.len()
    }

    /// The next key point, the first after the last (s).
    pub fn advance(&mut self) -> f64 {
        self.at = (self.at + 1) % self.points.len();
        self.point_s()
    }
}

/// Adds to `points` those of `wanted` that are within the track and apart from the points
/// held, while there is room.
fn keep_apart(points: &mut Vec<f64>, wanted: impl Iterator<Item = f64>, duration_s: f64) {
    for at_s in wanted {
        let inside = (0.0..duration_s).contains(&at_s);
        if inside && points.len() < MAX_POINTS && points.iter().all(|p| (p - at_s).abs() >= MIN_GAP_S) {
            points.push(at_s);
        }
    }
}

fn cues_by_time(cues: &[Cue], wanted: impl Fn(CueSlot) -> bool) -> impl Iterator<Item = f64> {
    let mut times: Vec<f64> = cues.iter().filter(|c| wanted(c.slot)).map(|c| c.position_s).collect();
    times.sort_by(f64::total_cmp);
    times.into_iter()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cues::Mark;

    fn points(keys: &PreviewKeys) -> Vec<f64> {
        keys.points.clone()
    }

    fn hot(n: u8, at_s: f64) -> Cue {
        Cue::point(CueSlot::Hot(n), at_s)
    }

    #[test]
    fn a_track_without_data_has_points_spread_over_its_length() {
        let keys = PreviewKeys::of(200.0, None, &[]);
        assert_eq!(points(&keys), [50.0, 100.0, 150.0]);
        assert_eq!(keys.point_s(), 50.0, "it starts at the first");
    }

    #[test]
    fn the_first_beat_then_the_cues_in_time_order_are_the_points() {
        let cues = [hot(1, 120.0), Cue::point(CueSlot::Main, 30.0), hot(0, 75.0)];
        let keys = PreviewKeys::of(300.0, Some(0.4), &cues);
        assert_eq!(points(&keys), [0.4, 30.0, 75.0, 120.0]);
    }

    #[test]
    fn only_the_first_four_cues_are_kept_and_six_points_at_most() {
        let cues: Vec<Cue> = (0..8).map(|n| hot(n, 20.0 + f64::from(n) * 20.0)).collect();
        let keys = PreviewKeys::of(300.0, Some(1.0), &cues);
        assert_eq!(points(&keys), [1.0, 20.0, 40.0, 60.0, 80.0]);
        let marked = [
            Cue::point(CueSlot::Mark(Mark::IntroEnd), 100.0),
            Cue::point(CueSlot::Mark(Mark::OutroStart), 200.0),
        ];
        let all: Vec<Cue> = cues.into_iter().chain(marked).collect();
        let full = PreviewKeys::of(300.0, Some(1.0), &all);
        assert_eq!(full.count(), MAX_POINTS);
        assert_eq!(points(&full), [1.0, 20.0, 40.0, 60.0, 80.0, 100.0]);
    }

    #[test]
    fn points_closer_than_eight_seconds_are_left_out() {
        let cues = [hot(0, 10.0), hot(1, 17.9), hot(2, 18.0)];
        let keys = PreviewKeys::of(300.0, Some(2.0), &cues);
        assert_eq!(points(&keys)[..3], [2.0, 10.0, 18.0]);
    }

    #[test]
    fn a_track_with_few_points_is_completed_by_the_spread_ones() {
        let keys = PreviewKeys::of(200.0, Some(0.5), &[]);
        assert_eq!(points(&keys), [0.5, 50.0, 100.0, 150.0]);
        let marked = [Cue::point(CueSlot::Mark(Mark::OutroStart), 145.0)];
        let keys = PreviewKeys::of(200.0, Some(0.5), &marked);
        assert_eq!(points(&keys), [0.5, 50.0, 100.0, 145.0], "150 s is too near the outro");
    }

    #[test]
    fn points_outside_the_track_are_ignored() {
        let cues = [hot(0, -3.0), hot(1, 250.0)];
        let keys = PreviewKeys::of(200.0, Some(300.0), &cues);
        assert_eq!(points(&keys), [50.0, 100.0, 150.0]);
        assert_eq!(points(&PreviewKeys::of(0.0, None, &[])), [0.0], "never none");
    }

    #[test]
    fn it_goes_to_the_next_point_and_around_after_the_last() {
        let mut keys = PreviewKeys::of(200.0, None, &[]);
        assert_eq!((keys.at(), keys.count()), (0, 3));
        assert_eq!(keys.advance(), 100.0);
        assert_eq!(keys.advance(), 150.0);
        assert_eq!(keys.advance(), 50.0);
        assert_eq!(keys.at(), 0);
    }
}

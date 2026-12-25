//! Moving around the track: loops, loop rolls, slices, jumps, slip, censor and reverse.
//!
//! A record in absolute mode decides where the track is, so none of this applies to it.

use super::{Deck, DriveMode, QueuedJump};
use crate::grid::BeatGrid;
use crate::looping::LoopRegion;

#[derive(Default)]
pub(crate) struct Transport {
    pub(super) loop_region: Option<LoopRegion>,
    pub(super) loop_active: bool,
    /// Start marked by LOOP IN, waiting for LOOP OUT.
    pub(super) loop_in_s: Option<f64>,
    pub(super) slip_mode: bool,
    /// Where the track would be without the loop, roll, censor or reverse in progress.
    pub(super) shadow_s: Option<f64>,
    pub(super) rolling: bool,
    /// The loop stored when the roll came, and whether it took the track round: both back
    /// once the roll is let go.
    under_roll: (Option<LoopRegion>, bool),
    pub(super) censoring: bool,
    /// The reverse switched on, and held.
    pub(super) reversed: bool,
    reverse_held: bool,
}

impl Transport {
    /// The reverse plays the track backwards, switched on or held.
    pub(super) fn reversing(&self) -> bool {
        self.reversed || self.reverse_held
    }

    /// Where the track would be, `shadow_s` along, without the roll: round the loop under it.
    fn under_roll_at(&self, shadow_s: f64) -> f64 {
        match self.under_roll {
            (Some(region), true) if shadow_s >= region.end_s => region.wrap(shadow_s),
            _ => shadow_s,
        }
    }
}

/// Where a deck is in its track: for another deck playing it to take.
pub(crate) struct Place {
    position_s: f64,
    playing: bool,
    loop_region: Option<LoopRegion>,
    loop_active: bool,
}

/// A cue played this soon after a beat starts at once, as late as the beat was.
const JUST_PLAYED_S: f64 = 0.03;

impl Deck {
    /// Its place; during a roll or a censor, the one it comes back to, out of the roll's loop.
    pub(crate) fn place(&self) -> Place {
        let t = &self.transport;
        let position_s = match t.shadow_s {
            Some(shadow) if t.rolling => t.under_roll_at(shadow),
            Some(shadow) if t.censoring => shadow,
            _ => self.playhead.position_s(),
        };
        let (loop_region, loop_active) =
            if t.rolling { t.under_roll } else { (t.loop_region, t.loop_active) };
        Place { position_s, playing: self.playing, loop_region, loop_active }
    }

    /// Takes the place of another deck in the same track: an instant double.
    pub(crate) fn take_place(&mut self, place: Place) {
        self.playhead.seek_s(place.position_s);
        self.set_playing(place.playing);
        self.set_loop(place.loop_region, place.loop_active);
    }

    /// Forgets everything tied to the previous track; its grid given back, to be freed off the
    /// audio thread.
    pub(crate) fn reset_track_state(&mut self) -> Option<BeatGrid> {
        let grid = self.grid.take();
        self.sync.reset();
        self.vinyl.take_back();
        self.transport = Transport { slip_mode: self.transport.slip_mode, ..Transport::default() };
        self.playhead.set_loop(None);
        self.jog = Default::default();
        self.push = Default::default();
        self.queued_jump = None;
        self.motor = Default::default();
        self.hand = None;
        self.jog_hand = None;
        self.bar_mix.reset();
        self.search = Default::default();
        grid
    }

    /// The loop set, playing or not; one playing around the playhead that no longer holds it
    /// (an edge moved past it) takes it back, in phase.
    pub(crate) fn set_loop(&mut self, region: Option<LoopRegion>, active: bool) {
        if !self.controls_position() {
            return;
        }
        let playing = self.transport.loop_region.filter(|_| self.transport.loop_active);
        let position = self.playhead.position_s();
        if let (Some(before), Some(now)) = (playing, region.filter(|_| active)) {
            if before.contains(position) && !now.contains(position) {
                self.playhead.seek_s(now.wrap(position));
            }
        }
        self.transport.loop_region = region;
        self.activate_loop(active && region.is_some());
    }

    pub(crate) fn beat_loop(&mut self, beats: f64, quantize: bool) {
        let Some(grid) = &self.grid else { return };
        if !self.controls_position() || beats <= 0.0 {
            return;
        }
        self.transport.loop_region =
            Some(LoopRegion::of_beats(grid, self.playhead.position_s(), beats, quantize));
        self.activate_loop(true);
    }

    /// Marks where the next loop starts (LOOP IN).
    pub(crate) fn loop_in(&mut self, quantize: bool) {
        if self.controls_position() {
            self.transport.loop_in_s = Some(self.snapped(self.playhead.position_s(), quantize));
        }
    }

    /// Ends the loop here and plays it (LOOP OUT): from LOOP IN, or else from the start of
    /// the stored loop, whose end moves.
    pub(crate) fn loop_out(&mut self, quantize: bool) {
        if !self.controls_position() {
            return;
        }
        let start = self.transport.loop_in_s.or(self.transport.loop_region.map(|r| r.start_s));
        let end_s = self.snapped(self.playhead.position_s(), quantize);
        let Some(start_s) = start.filter(|&s| s < end_s) else { return };
        self.transport.loop_in_s = None;
        self.transport.loop_region = Some(LoopRegion { start_s, end_s });
        // the end snapped to a beat already played: back into the loop, in phase
        let position = self.playhead.position_s();
        if position >= end_s {
            self.playhead.seek_s(LoopRegion { start_s, end_s }.wrap(position));
        }
        self.activate_loop(true);
    }

    /// `Some(beats)`: loops while held, the track carrying on underneath, or gives the roll
    /// playing that length from its start; `None`: release, back where the track would be, in the
    /// loop it played if it did.
    pub(crate) fn loop_roll(&mut self, beats: Option<f64>, quantize: bool) {
        match beats {
            Some(beats) if !self.transport.rolling => {
                self.start_roll();
                self.beat_loop(beats, quantize);
            }
            Some(beats) => {
                if let (Some(grid), Some(region)) = (&self.grid, self.transport.loop_region) {
                    let resized = LoopRegion::of_beats(grid, region.start_s, beats, false);
                    self.set_loop(Some(resized), true);
                }
            }
            None if self.transport.rolling => {
                self.transport.rolling = false;
                let (region, round) = self.transport.under_roll;
                self.transport.loop_region = region;
                if round {
                    // with slip, that loop's own goes on
                    let t = &mut self.transport;
                    let shadow = if t.slip_mode { t.shadow_s } else { t.shadow_s.take() };
                    if let Some(shadow) = shadow {
                        self.playhead.seek_s(self.transport.under_roll_at(shadow));
                    }
                    self.activate_loop(true);
                } else {
                    self.activate_loop(false);
                    self.end_slip();
                }
            }
            _ => {}
        }
    }

    /// `Some(region)`: plays that slice of the track round and round while held, the track
    /// carrying on underneath; with quantize it comes in where the beat is. `None`: release.
    pub(crate) fn slice(&mut self, region: Option<LoopRegion>, quantize: bool) {
        let Some(region) = region else { return self.loop_roll(None, quantize) };
        if !self.controls_position() || region.length_s() <= 0.0 {
            return;
        }
        self.start_roll();
        let position = self.playhead.position_s();
        let landing = match self.grid {
            Some(_) if quantize => region.start_s + (position - region.start_s).rem_euclid(region.length_s()),
            _ => region.start_s,
        };
        self.transport.loop_region = Some(region);
        self.playhead.seek_s(landing);
        self.activate_loop(true);
    }

    pub(crate) fn exit_loop(&mut self) {
        self.activate_loop(false);
    }

    /// Toggles the stored loop; turning it on past its end goes back to its start.
    pub(crate) fn reloop(&mut self) {
        let Some(region) = self.transport.loop_region else {
            return;
        };
        if self.transport.loop_active {
            self.activate_loop(false);
        } else if self.controls_position() {
            if self.playhead.position_s() >= region.end_s {
                self.playhead.seek_s(region.start_s);
            }
            self.activate_loop(true);
        }
    }

    /// Halves or doubles the stored loop from its start; a loop playing that ends behind the
    /// playhead takes it back, in phase.
    pub(crate) fn scale_loop(&mut self, factor: f64) {
        if let Some(region) = self.transport.loop_region.filter(|_| factor > 0.0) {
            let scaled = region.scaled(factor);
            self.transport.loop_region = Some(scaled);
            let position = self.playhead.position_s();
            if self.transport.loop_active && region.contains(position) && position >= scaled.end_s {
                self.playhead.seek_s(scaled.wrap(position));
            }
            self.activate_loop(self.transport.loop_active);
        }
    }

    /// Moves by whole beats; an active loop around the playhead moves along.
    pub(crate) fn beat_jump(&mut self, beats: f64) {
        let Some(grid) = &self.grid else { return };
        if !self.controls_position() {
            return;
        }
        let moved = |s: f64| grid.time_of(grid.beats_at(s) + beats);
        let position = self.playhead.position_s();
        let landing = moved(position);
        let region = self
            .transport
            .loop_region
            .filter(|r| self.transport.loop_active && r.contains(position))
            .map(|r| LoopRegion { start_s: moved(r.start_s), end_s: moved(r.end_s) });
        if let Some(region) = region {
            self.transport.loop_region = Some(region);
            self.activate_loop(true);
        }
        self.playhead.seek_s(landing);
    }

    /// The track to `target_s` (a cue); playing on a grid with quantize on, steps of
    /// `quantize` beats, the cue starts on a step, as Serato plays it: on the next one, or at
    /// once one just played, each press starting it again. In hand, the track goes there at once.
    pub(crate) fn jump(&mut self, target_s: f64, quantize: Option<f64>) {
        if !self.controls_position() {
            return;
        }
        self.queued_jump = None;
        let position = self.playhead.position_s();
        let by_itself = self.is_moving() && self.hand.is_none() && self.jog_hand.is_none();
        let (Some(grid), Some(step)) = (self.grid.as_ref().filter(|_| by_itself), quantize) else {
            self.playhead.seek_s(target_s);
            return;
        };
        let at = (grid.beats_at(position) / step).floor() * step;
        let since = position - grid.time_of(at);
        if since <= JUST_PLAYED_S {
            self.playhead.seek_s(target_s + since);
        } else {
            self.queued_jump = Some(QueuedJump { target_s, beat_s: grid.time_of(at + step) });
        }
    }

    pub(crate) fn set_slip(&mut self, enabled: bool) {
        self.transport.slip_mode = enabled;
        if !enabled && !self.transport.rolling && !self.transport.censoring {
            self.transport.shadow_s = None;
        }
    }

    /// Plays backwards while held, then lands where the track would have been.
    pub(crate) fn censor(&mut self, active: bool) {
        if active == self.transport.censoring || !self.controls_position() {
            return;
        }
        self.transport.censoring = active;
        if active {
            self.start_slip();
        } else {
            self.land();
        }
    }

    pub(crate) fn set_reverse(&mut self, enabled: bool) {
        self.reverse(|t| t.reversed = enabled);
    }

    pub(crate) fn hold_reverse(&mut self, held: bool) {
        self.reverse(|t| t.reverse_held = held);
    }

    /// Changes the reverse; with slip, the track goes on underneath while it plays backwards
    /// and comes back where it would be.
    fn reverse(&mut self, change: impl FnOnce(&mut Transport)) {
        if !self.controls_position() {
            return;
        }
        let was = self.transport.reversing();
        change(&mut self.transport);
        let t = &self.transport;
        match (was, t.reversing()) {
            (false, true) if t.slip_mode => self.start_slip(),
            (true, false) if t.slip_mode && !t.censoring && !t.rolling => self.land(),
            _ => {}
        }
    }

    pub(super) fn advance_shadow(&mut self, seconds: f64) {
        if !self.is_moving() {
            return;
        }
        let rate = self.tempo_rate();
        if let Some(shadow) = self.transport.shadow_s.as_mut() {
            *shadow += rate * seconds;
        }
    }

    fn activate_loop(&mut self, active: bool) {
        let was_active = self.transport.loop_active;
        self.transport.loop_active = active;
        self.playhead.set_loop(self.transport.loop_region.filter(|_| active));
        if self.transport.slip_mode && !self.transport.rolling {
            match (was_active, active) {
                (false, true) => self.start_slip(),
                (true, false) => self.end_slip(),
                _ => {}
            }
        }
    }

    /// A roll comes over the stored loop, kept for when it is let go, the track carrying on
    /// underneath.
    fn start_roll(&mut self) {
        if self.transport.rolling {
            return;
        }
        let t = &self.transport;
        let position = self.playhead.position_s();
        let round = t.loop_active && t.loop_region.is_some_and(|r| position < r.end_s);
        self.transport.under_roll = (t.loop_region, round);
        self.transport.rolling = true;
        self.start_slip();
    }

    fn start_slip(&mut self) {
        if self.transport.shadow_s.is_none() {
            self.transport.shadow_s = Some(self.playhead.position_s());
        }
    }

    fn end_slip(&mut self) {
        if let Some(shadow) = self.transport.shadow_s.take() {
            self.playhead.seek_s(shadow);
        }
    }

    /// Back where the track would have been: round the loop taking the playhead round, whose
    /// slip, or roll, goes on; else out of the slip.
    fn land(&mut self) {
        let position = self.playhead.position_s();
        let t = &mut self.transport;
        let Some(region) = t.loop_region.filter(|r| t.loop_active && r.contains(position)) else {
            return self.end_slip();
        };
        let shadow = if t.slip_mode || t.rolling { t.shadow_s } else { t.shadow_s.take() };
        if let Some(shadow) = shadow {
            self.playhead.seek_s(region.wrap(shadow));
        }
    }

    fn snapped(&self, position_s: f64, quantize: bool) -> f64 {
        match &self.grid {
            Some(grid) if quantize => grid.nearest_beat_s(position_s),
            _ => position_s,
        }
    }

    /// The track run through at `speed` seconds a second beside its play (back below zero),
    /// while a search key is held; 0 lets it go.
    pub(crate) fn search(&mut self, speed: f64) {
        self.search.set(speed);
    }

    /// A search's jump of `seconds` (back below zero), within the track.
    pub(crate) fn search_by(&mut self, seconds: f64) {
        if self.controls_position() {
            let to = self.playhead.position_s() + seconds;
            self.playhead.seek_s(to.clamp(0.0, self.playhead.duration_s()));
        }
    }

    fn controls_position(&self) -> bool {
        self.playhead.is_loaded() && self.drive_mode() != DriveMode::Absolute
    }
}

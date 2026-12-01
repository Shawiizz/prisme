//! A deck's cues, kept in the library: its main cue point, which a CDJ's cue key plays from,
//! its hot cues, and the marks of its intro and its outro. A cue changed changes at once on every
//! deck playing the file, then is kept in the library in turn (see `Actions::keep`); the
//! interface hears of it with the decks' tracks.

use super::{Actions, Performing, Reply};
use crate::auto_dj::Takeover;
use crate::error::AppResult;
use crate::state::{lock, AppState, LoadedTrack};
use prisme_actions::cue::{self, CuePress};
use prisme_actions::screen::Drive;
use prisme_control::{CueMark, DeckAction};
use prisme_engine::{BeatGrid, Command, LoopRegion};
use prisme_library::{Cue, CueSlot, Mark};
use tauri::AppHandle;

/// Two loops this close at both edges are one (s).
const SAME_LOOP_S: f64 = 1e-6;

impl Performing<'_> {
    /// The cue key of `deck` pressed (`held`) or let go (see `prisme_actions::cue`): let go
    /// while it plays from the cue point, back there.
    pub(super) fn cue(&self, deck: usize, held: bool) -> AppResult<()> {
        if !held {
            return if self.take_cue_preview(deck) { self.to_cue(deck, Some(false)) } else { Ok(()) };
        }
        let Ok(status) = self.state.deck_status(deck) else { return Ok(()) };
        match cue::pressed(&status, main_cue_s(self.state, deck)) {
            None => Ok(()),
            Some(CuePress::Back) => self.to_cue(deck, Some(false)),
            Some(CuePress::Preview) => {
                self.memory().decks[deck].cue_preview = true;
                self.set_playing(deck, true)
            }
            Some(CuePress::Set(at_s)) => {
                let cue_s = self.set_main_cue(deck, at_s)?;
                self.seek(deck, cue_s)
            }
        }
    }

    /// PLAY: the deck plays or pauses; pressed while the cue key plays from the cue point, the
    /// deck plays on once the cue key is let go, as on a CDJ. A track just put on the deck
    /// plays, whether the engine has taken it yet or not.
    pub(super) fn play(&self, deck: usize) -> AppResult<()> {
        if self.take_cue_preview(deck) || lock(&self.state.tracks)[deck].is_none() {
            return Ok(());
        }
        match self.state.deck_status(deck) {
            Ok(status) => self.set_playing(deck, !status.playing),
            Err(_) => Ok(()),
        }
    }

    /// Whether the cue key of `deck` played from the cue point, which it no longer does.
    fn take_cue_preview(&self, deck: usize) -> bool {
        std::mem::take(&mut self.memory().decks[deck].cue_preview)
    }

    /// To the main cue point of `deck` (the start without one), then playing, stopped or as it
    /// was (`then`).
    pub(super) fn to_cue(&self, deck: usize, then: Option<bool>) -> AppResult<()> {
        self.to(deck, main_cue_s(self.state, deck), then)
    }

    /// To `seconds` into the track on `deck`, then playing, stopped or as it was (`then`).
    pub(super) fn to(&self, deck: usize, seconds: f64, then: Option<bool>) -> AppResult<()> {
        self.seek(deck, seconds)?;
        then.map_or(Ok(()), |playing| self.set_playing(deck, playing))
    }

    /// The main cue point where `deck` plays (on the nearest beat with quantize). A stopped
    /// deck goes there, on the cue point then; a playing one plays on, with no jump in the
    /// music, and a record holding the deck in place keeps it where it is.
    pub(super) fn set_cue_here(&self, deck: usize) -> AppResult<()> {
        let Ok(status) = self.state.deck_status(deck) else { return Ok(()) };
        if !status.loaded {
            return Ok(());
        }
        let cue_s = self.set_main_cue(deck, status.position_s)?;
        if cue::playing(&status) || self.state.drive(deck) == Drive::Absolute {
            Ok(())
        } else {
            self.seek(deck, cue_s)
        }
    }

    /// Stores the main cue point of `deck` at `seconds` (on the nearest beat with quantize):
    /// where it went.
    fn set_main_cue(&self, deck: usize, seconds: f64) -> AppResult<f64> {
        let quantize = self.state.preferences.read(|p| p.dj.quantize);
        let cue = self
            .state
            .with_track(deck, |track| Cue::point(CueSlot::Main, snapped(track.grid(), seconds, quantize)))?;
        let position_s = cue.position_s;
        self.put_cue(deck, cue)?;
        Ok(position_s)
    }

    /// Hot cue `slot` of `deck` pressed: the track jumps there, a saved loop playing, or out of
    /// it if it plays already; an empty slot is set where the track is (the loop playing, if
    /// one does). The Auto DJ lets the deck go.
    pub(super) fn hot_cue(&self, deck: usize, slot: usize) -> AppResult<()> {
        let Ok(cue) = self.state.with_track(deck, |t| t.cue(hot(slot)).cloned()) else { return Ok(()) };
        self.take_over(Takeover::Transport(deck));
        match cue {
            Some(cue) => {
                if let Some(region) = saved_loop(&cue) {
                    if self.plays(deck, region) {
                        return self.state.send(Command::ExitLoop { deck });
                    }
                    self.state.send(Command::SetLoop { deck, region: Some(region), active: true })?;
                }
                self.state.send(Command::Jump { deck, seconds: cue.position_s })
            }
            None => self.set_hot_cue(deck, slot),
        }
    }

    /// Mark `mark` of `deck` pressed: the track jumps there, or it is set where the track is (on
    /// the nearest beat with quantize). The Auto DJ lets the deck go.
    pub(super) fn mark(&self, deck: usize, mark: CueMark) -> AppResult<()> {
        let slot = mark_slot(mark);
        let Ok(at_s) = self.state.with_track(deck, |t| t.cue(slot).map(|c| c.position_s)) else {
            return Ok(());
        };
        match at_s {
            Some(seconds) => {
                self.take_over(Takeover::Transport(deck));
                self.state.send(Command::Jump { deck, seconds })
            }
            None => {
                let status = self.state.deck_status(deck)?;
                let cue = Cue::point(slot, self.snapped_to_beat(deck, status.position_s));
                self.put_cue(deck, cue)
            }
        }
    }

    /// Cue `slot` of the track on `deck` put at `seconds` (on the nearest beat with quantize), a
    /// saved loop keeping its length, and moving along if it plays: by the DJ's hand on the
    /// waveform.
    pub(super) fn move_cue(&self, deck: usize, slot: CueSlot, seconds: f64) -> AppResult<()> {
        let Some(cue) = self.state.with_track(deck, |t| t.cue(slot).cloned())? else { return Ok(()) };
        let position_s = self.snapped_to_beat(deck, seconds.max(0.0));
        if let Some(region) = saved_loop(&cue).filter(|region| self.plays(deck, *region)) {
            let moved = region.shifted(position_s - cue.position_s);
            self.state.send(Command::SetLoop { deck, region: Some(moved), active: true })?;
        }
        self.put_cue(deck, Cue { position_s, ..cue })
    }

    /// Whether `deck` plays the loop `region`.
    fn plays(&self, deck: usize, region: LoopRegion) -> bool {
        let looping = self.state.deck_status(deck).map(|s| s.looping).ok();
        looping.is_some_and(|l| {
            l.active
                && l.region.is_some_and(|r| {
                    (r.start_s - region.start_s).abs() < SAME_LOOP_S
                        && (r.end_s - region.end_s).abs() < SAME_LOOP_S
                })
        })
    }

    /// `seconds` on the nearest beat of the track on `deck` with quantize, else as it is.
    fn snapped_to_beat(&self, deck: usize, seconds: f64) -> f64 {
        let quantize = self.state.preferences.read(|p| p.dj.quantize);
        let grid = self.state.with_track(deck, |t| t.grid()).ok().flatten();
        snapped(grid, seconds, quantize)
    }

    /// `seconds` on the quantize's steps of the track on `deck` if it is on, else as it is.
    pub(super) fn snapped(&self, deck: usize, seconds: f64) -> f64 {
        let (quantize, step) = self.state.preferences.read(|p| (p.dj.quantize, p.dj.quantize_step.beats()));
        match self.state.with_track(deck, |t| t.grid()).ok().flatten() {
            Some(grid) if quantize => grid.nearest_s(seconds, step),
            _ => seconds,
        }
    }

    /// Sets hot cue `slot` of `deck` where the track is (on the nearest beat with quantize), or
    /// as a saved loop if a loop plays.
    fn set_hot_cue(&self, deck: usize, slot: usize) -> AppResult<()> {
        let status = self.state.deck_status(deck)?;
        let quantize = self.state.preferences.read(|p| p.dj.quantize);
        let cue = self.state.with_track(deck, |track| {
            match status.looping.region.filter(|_| status.looping.active) {
                Some(region) => Cue::looped(hot(slot), region.start_s, region.length_s()),
                None => Cue::point(hot(slot), snapped(track.grid(), status.position_s, quantize)),
            }
        })?;
        self.put_cue(deck, cue)
    }

    /// Takes cue `slot` off the track on `deck`.
    pub(super) fn delete_cue(&self, deck: usize, slot: CueSlot) -> AppResult<()> {
        let path = self.state.with_track(deck, |track| track.path.clone())?;
        self.state.change_file(&path, |track| track.remove_cue(slot));
        self.keep(move |library| library.delete_cue(&path, slot));
        Ok(())
    }

    /// `cue` for the track on `deck`, on every deck playing it, then in the library.
    fn put_cue(&self, deck: usize, cue: Cue) -> AppResult<()> {
        let path = self.state.with_track(deck, |track| track.path.clone())?;
        self.state.change_file(&path, |track: &mut LoadedTrack| track.put_cue(cue.clone()));
        self.keep(move |library| library.save_cue(&path, &cue));
        Ok(())
    }
}

/// Where the main cue point of `deck` is: the start of its track without one.
fn main_cue_s(state: &AppState, deck: usize) -> f64 {
    let cue = state.with_track(deck, |t| t.cue(CueSlot::Main).map(|c| c.position_s));
    cue.ok().flatten().unwrap_or(0.0)
}

/// The loop a cue saves, if it saves one.
fn saved_loop(cue: &Cue) -> Option<LoopRegion> {
    cue.loop_length_s.map(|length_s| LoopRegion { start_s: cue.position_s, end_s: cue.position_s + length_s })
}

/// Hot cue `slot` of an action: one of the 16.
fn hot(slot: usize) -> CueSlot {
    CueSlot::Hot(slot as u8)
}

/// Where the library keeps the mark an action names.
pub fn mark_slot(mark: CueMark) -> CueSlot {
    CueSlot::Mark(match mark {
        CueMark::IntroStart => Mark::IntroStart,
        CueMark::IntroEnd => Mark::IntroEnd,
        CueMark::OutroStart => Mark::OutroStart,
        CueMark::OutroEnd => Mark::OutroEnd,
    })
}

impl Actions {
    /// Cue `slot` of the track on `deck` dragged to `seconds` on the waveform, in its turn;
    /// `reply` hears how it went.
    pub fn drag_cue(&self, app: &AppHandle, deck: usize, slot: CueSlot, seconds: f64, reply: Reply) {
        self.by_hand(app, deck, DeckAction::CueSet, reply, move |hand| hand.move_cue(deck, slot, seconds));
    }
}

fn snapped(grid: Option<BeatGrid>, position_s: f64, quantize: bool) -> f64 {
    match grid {
        Some(grid) if quantize => grid.nearest_beat_s(position_s),
        _ => position_s,
    }
}

#[cfg(test)]
mod tests {
    use crate::actions::bench::Bench;
    use crate::state::lock;
    use prisme_library::CueSlot;

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 0.05
    }

    /// `id` pressed then let go, the engine run after each.
    fn press(bench: &Bench, id: &str) {
        bench.press(id, 1.0).unwrap();
        bench.run(0.01);
        bench.press(id, 0.0).unwrap();
        bench.run(0.01);
    }

    fn main_cue(bench: &Bench, deck: usize) -> Option<f64> {
        bench.state.with_track(deck, |t| t.cue(CueSlot::Main).map(|c| c.position_s)).unwrap()
    }

    #[test]
    fn the_cue_held_on_the_cue_point_plays_until_let_go_then_goes_back_there() {
        let bench = Bench::new();
        bench.load(0, 60.0, None);
        bench.press("deck1.cue", 1.0).unwrap();
        bench.run(0.5);
        assert!(bench.status(0).playing);
        bench.press("deck1.cue", 0.0).unwrap();
        bench.run(0.01);
        let status = bench.status(0);
        assert!(!status.playing);
        assert_eq!(status.position_s, 0.0);
    }

    #[test]
    fn the_cue_held_on_the_cue_point_and_play_pressed_plays_on_once_the_cue_is_let_go() {
        let bench = Bench::new();
        bench.load(0, 60.0, None);
        bench.press("deck1.cue", 1.0).unwrap();
        bench.run(0.2);
        press(&bench, "deck1.play");
        bench.press("deck1.cue", 0.0).unwrap();
        bench.run(0.2);
        let status = bench.status(0);
        assert!(status.playing && status.position_s > 0.3);
        press(&bench, "deck1.play");
        assert!(!bench.status(0).playing, "PLAY pauses it then");
    }

    #[test]
    fn the_cue_pressed_playing_goes_back_to_the_cue_point_stopped_elsewhere_sets_it_there() {
        let bench = Bench::new();
        bench.load(0, 60.0, Some(120.0));
        press(&bench, "deck1.play");
        bench.run(1.2);
        press(&bench, "deck1.cue");
        let status = bench.status(0);
        assert!(!status.playing && status.position_s == 0.0);
        bench.state.update_preferences(|p| p.dj.quantize = true);
        bench.at(0, 1.3);
        press(&bench, "deck1.cue");
        assert_eq!(main_cue(&bench, 0), Some(1.5), "on the nearest beat");
        assert_eq!(bench.status(0).position_s, 1.5);
        bench.press("deck1.cue", 1.0).unwrap();
        bench.run(0.1);
        assert!(bench.status(0).playing, "on it, it plays while held");
    }

    #[test]
    fn the_cue_set_while_playing_plays_on_and_stopped_puts_the_track_on_it() {
        let bench = Bench::new();
        bench.load(0, 60.0, Some(120.0));
        bench.state.update_preferences(|p| p.dj.quantize = true);
        press(&bench, "deck1.play");
        bench.run(1.2);
        press(&bench, "deck1.cue.set");
        let status = bench.status(0);
        assert_eq!(main_cue(&bench, 0), Some(1.0));
        assert!(status.playing && status.position_s > 1.2, "no jump in the music");
        press(&bench, "deck1.play");
        bench.at(0, 2.2);
        press(&bench, "deck1.cue.set");
        assert_eq!(main_cue(&bench, 0), Some(2.0));
        assert_eq!(bench.status(0).position_s, 2.0);
    }

    #[test]
    fn the_keys_to_the_cue_the_start_and_the_end() {
        let bench = Bench::new();
        bench.load(1, 60.0, None);
        lock(&bench.state.tracks)[1]
            .as_mut()
            .unwrap()
            .put_cue(prisme_library::Cue::point(CueSlot::Main, 10.0));
        press(&bench, "deck2.cue.play");
        assert!(bench.status(1).playing && close(bench.status(1).position_s, 10.0));
        press(&bench, "deck2.cue.goto");
        assert!(bench.status(1).playing, "as it was");
        press(&bench, "deck2.cue.stop");
        assert!(!bench.status(1).playing && bench.status(1).position_s == 10.0);
        press(&bench, "deck2.start.play");
        assert!(bench.status(1).playing && close(bench.status(1).position_s, 0.0));
        press(&bench, "deck2.start.keep");
        assert!(bench.status(1).playing);
        press(&bench, "deck2.start");
        assert!(!bench.status(1).playing && bench.status(1).position_s == 0.0);
        press(&bench, "deck2.end");
        assert_eq!(bench.status(1).position_s, 60.0);
    }

    #[test]
    fn a_hot_cue_on_an_empty_slot_is_set_and_the_next_press_jumps_there() {
        let bench = Bench::new();
        bench.load(0, 60.0, None);
        bench.at(0, 30.0);
        press(&bench, "deck1.hotcue3");
        let set = bench.state.with_track(0, |t| t.cue(CueSlot::Hot(2)).map(|c| c.position_s)).unwrap();
        assert_eq!(set, Some(30.0));
        bench.actions.settle();
        assert_eq!(bench.library.cues(std::path::Path::new("deck0.flac")).unwrap().len(), 1, "kept");
        bench.at(0, 0.0);
        press(&bench, "deck1.hotcue3");
        assert_eq!(bench.status(0).position_s, 30.0);
        press(&bench, "deck1.hotcue3.delete");
        assert!(bench.state.with_track(0, |t| t.cues.is_empty()).unwrap());
        bench.actions.settle();
        assert!(bench.library.cues(std::path::Path::new("deck0.flac")).unwrap().is_empty());
    }

    #[test]
    fn a_hot_cue_set_while_a_loop_plays_keeps_it_and_plays_it_again() {
        let bench = Bench::new();
        bench.load(0, 60.0, Some(120.0));
        press(&bench, "deck1.loop.4");
        press(&bench, "deck1.play");
        bench.run(0.5);
        press(&bench, "deck1.hotcue1");
        let cue = bench.state.with_track(0, |t| t.cue(CueSlot::Hot(0)).cloned()).unwrap().unwrap();
        assert_eq!((cue.position_s, cue.loop_length_s), (0.0, Some(2.0)));
        press(&bench, "deck1.loop");
        assert!(!bench.status(0).looping.active);
        press(&bench, "deck1.hotcue1");
        assert!(bench.status(0).looping.active);
    }

    #[test]
    fn a_saved_loop_pressed_while_it_plays_is_left() {
        let bench = Bench::new();
        bench.load(0, 60.0, Some(120.0));
        press(&bench, "deck1.loop.4");
        press(&bench, "deck1.play");
        bench.run(0.5);
        press(&bench, "deck1.hotcue1");
        press(&bench, "deck1.hotcue1");
        let status = bench.status(0);
        assert!(!status.looping.active && status.playing, "out of the loop, playing on");
        press(&bench, "deck1.hotcue1");
        assert!(bench.status(0).looping.active, "in it again");
    }

    #[test]
    fn a_mark_is_set_where_the_track_is_then_gone_to_and_deleted() {
        let bench = Bench::new();
        bench.load(0, 60.0, Some(120.0));
        bench.state.update_preferences(|p| p.dj.quantize = true);
        bench.at(0, 40.2);
        press(&bench, "deck1.outro.start");
        let outro = |bench: &Bench| {
            let slot = super::mark_slot(prisme_control::CueMark::OutroStart);
            bench.state.with_track(0, |t| t.cue(slot).map(|c| c.position_s)).unwrap()
        };
        assert_eq!(outro(&bench), Some(40.0), "on the nearest beat");
        bench.at(0, 3.0);
        press(&bench, "deck1.outro.start");
        assert_eq!(bench.status(0).position_s, 40.0);
        assert_eq!(outro(&bench), Some(40.0), "kept");
        bench.actions.settle();
        assert_eq!(bench.library.cues(std::path::Path::new("deck0.flac")).unwrap().len(), 1, "kept");
        press(&bench, "deck1.outro.start.delete");
        assert_eq!(outro(&bench), None);
        assert!(bench.state.with_track(0, |t| t.cue(CueSlot::Hot(0)).is_none()).unwrap());
    }

    #[test]
    fn a_cue_dragged_moves_with_its_loop_on_the_beat_with_quantize() {
        let bench = Bench::new();
        bench.load(0, 60.0, Some(120.0));
        lock(&bench.state.tracks)[0].as_mut().unwrap().put_cue(prisme_library::Cue::looped(
            CueSlot::Hot(4),
            8.0,
            2.0,
        ));
        bench.state.update_preferences(|p| p.dj.quantize = false);
        let hand = bench.performing(crate::actions::Source::Interface { confirmed: false });
        hand.move_cue(0, CueSlot::Hot(4), 12.3).unwrap();
        let cue =
            |bench: &Bench| bench.state.with_track(0, |t| t.cue(CueSlot::Hot(4)).cloned()).unwrap().unwrap();
        assert_eq!((cue(&bench).position_s, cue(&bench).loop_length_s), (12.3, Some(2.0)));
        bench.state.update_preferences(|p| p.dj.quantize = true);
        hand.move_cue(0, CueSlot::Hot(4), 12.3).unwrap();
        assert_eq!(cue(&bench).position_s, 12.5);
        bench.state.update_preferences(|p| p.dj.quantize = false);
        press(&bench, "deck1.hotcue5");
        press(&bench, "deck1.play");
        bench.run(0.1);
        hand.move_cue(0, CueSlot::Hot(4), 20.0).unwrap();
        bench.run(0.01);
        let status = bench.status(0);
        let region = status.looping.region.map(|r| (r.start_s, r.end_s));
        assert_eq!((status.looping.active, region), (true, Some((20.0, 22.0))), "playing, it moves along");
        assert!((20.0..22.0).contains(&status.position_s));
        hand.move_cue(0, CueSlot::Hot(5), 1.0).unwrap();
        assert!(bench.state.with_track(0, |t| t.cue(CueSlot::Hot(5)).is_none()).unwrap(), "none to move");
    }

    #[test]
    fn a_hot_cue_changes_on_every_deck_playing_the_file() {
        let bench = Bench::new();
        bench.load(0, 60.0, None);
        let double = lock(&bench.state.tracks)[0].as_ref().unwrap().double();
        lock(&bench.state.tracks)[1] = Some(double);
        press(&bench, "deck1.hotcue2");
        assert!(bench.state.with_track(1, |t| t.cue(CueSlot::Hot(1)).is_some()).unwrap());
        press(&bench, "deck2.hotcue2.delete");
        assert!(bench.state.with_track(0, |t| t.cues.is_empty()).unwrap());
    }

    #[test]
    fn the_cue_keys_of_a_deck_with_no_track_do_nothing() {
        let bench = Bench::new();
        for id in ["deck1.cue", "deck1.play", "deck1.cue.set", "deck1.hotcue1", "deck1.end"] {
            press(&bench, id);
        }
        assert!(!bench.status(0).playing);
    }
}

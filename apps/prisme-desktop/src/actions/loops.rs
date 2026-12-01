//! A deck's loops: set and left by its keys, the loop stored played again from its start with
//! the deck stopped, its edges gone to, moved by beats of the track's grid, or one of them alone,
//! finely.

use super::{transport, Actions, Performing, Reply};
use crate::error::AppResult;
use crate::state::lock;
use prisme_actions::pads::plays_loop;
use prisme_control::{Beats, DeckAction};
use prisme_engine::{BeatGrid, Command, LoopRegion, LoopStatus};
use serde::Deserialize;
use tauri::AppHandle;
use transport::LOOP_KEY_BEATS;

/// A step of an edge of a loop moved alone, in beats of the track's grid: fine enough to set it
/// on a sound off the beat.
const EDGE_STEP_BEATS: f64 = 1.0 / 32.0;
/// A step of an edge of a loop moved alone on a track without a grid (s).
const EDGE_STEP_S: f64 = 0.01;

/// An edge of a loop: where it starts, or where it ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS), ts(rename = "LoopEdge"))]
pub enum Edge {
    In,
    Out,
}

impl Performing<'_> {
    /// A loop key of `deck` pressed; none for the other keys.
    pub(super) fn loop_key(&self, deck: usize, action: DeckAction) -> Option<AppResult<()>> {
        let state = self.state;
        let send = |command| transport::send(state, deck, command);
        Some(match action {
            DeckAction::LoopIn => send(Command::LoopIn { deck }),
            DeckAction::LoopOut => send(Command::LoopOut { deck }),
            DeckAction::Reloop => send(Command::Reloop { deck }),
            DeckAction::LoopHalve => send(Command::ScaleLoop { deck, factor: 0.5 }),
            DeckAction::LoopDouble => send(Command::ScaleLoop { deck, factor: 2.0 }),
            DeckAction::LoopBeats(Beats(beats)) => self.loop_of(deck, beats),
            DeckAction::Loop => self.toggle_loop(deck, LOOP_KEY_BEATS),
            DeckAction::LoopSize => self.loop_of(deck, lock(&state.decks)[deck].size_beats),
            DeckAction::LoopClear => transport::set_loop(state, deck, None, None, false),
            DeckAction::ReloopStop => self.reloop_stopped(deck),
            DeckAction::LoopInGoto => self.to_loop_edge(deck, false),
            DeckAction::LoopOutGoto => self.to_loop_edge(deck, true),
            DeckAction::LoopMoveBack => self.move_loop(deck, -1),
            DeckAction::LoopMoveForward => self.move_loop(deck, 1),
            DeckAction::LoopInMoveBack => self.move_loop_edge(deck, Edge::In, -1),
            DeckAction::LoopInMoveForward => self.move_loop_edge(deck, Edge::In, 1),
            DeckAction::LoopOutMoveBack => self.move_loop_edge(deck, Edge::Out, -1),
            DeckAction::LoopOutMoveForward => self.move_loop_edge(deck, Edge::Out, 1),
            _ => return None,
        })
    }

    /// A loop of `beats` where `deck` plays, or out of the loop it plays.
    fn toggle_loop(&self, deck: usize, beats: f64) -> AppResult<()> {
        let looping = self.state.deck_status(deck).is_ok_and(|status| status.looping.active);
        let command = if looping { Command::ExitLoop { deck } } else { Command::BeatLoop { deck, beats } };
        transport::send(self.state, deck, command)
    }

    /// A loop of `beats` where `deck` plays, or out of it if it plays that loop.
    fn loop_of(&self, deck: usize, beats: f64) -> AppResult<()> {
        let status = self.state.deck_status(deck)?;
        let command = if plays_loop(&status.looping, beats) {
            Command::ExitLoop { deck }
        } else {
            Command::BeatLoop { deck, beats }
        };
        transport::send(self.state, deck, command)
    }

    /// The loop of `deck`, if one is stored.
    fn stored_loop(&self, deck: usize) -> Option<LoopStatus> {
        let looping = self.state.deck_status(deck).ok()?.looping;
        looping.region.is_some().then_some(looping)
    }

    /// Back to the start of the stored loop, playing it, the deck stopped.
    pub(super) fn reloop_stopped(&self, deck: usize) -> AppResult<()> {
        let Some(region) = self.stored_loop(deck).and_then(|l| l.region) else { return Ok(()) };
        transport::set_loop(self.state, deck, Some(region.start_s), Some(region.end_s), true)?;
        self.to(deck, region.start_s, Some(false))
    }

    /// To the start of the stored loop, or to its end.
    pub(super) fn to_loop_edge(&self, deck: usize, end: bool) -> AppResult<()> {
        let Some(region) = self.stored_loop(deck).and_then(|l| l.region) else { return Ok(()) };
        self.seek(deck, if end { region.end_s } else { region.start_s })
    }

    /// The stored loop moved by `beats` of the track's grid (back below zero), playing or not
    /// as it was: nothing without a grid.
    pub(super) fn move_loop(&self, deck: usize, beats: i32) -> AppResult<()> {
        let Some(looping) = self.stored_loop(deck) else { return Ok(()) };
        let grid = self.state.with_track(deck, |t| t.grid()).ok().flatten();
        let (Some(region), Some(grid)) = (looping.region, grid) else { return Ok(()) };
        let moved = |s: f64| grid.time_of(grid.beats_at(s) + f64::from(beats));
        transport::set_loop(
            self.state,
            deck,
            Some(moved(region.start_s)),
            Some(moved(region.end_s)),
            looping.active,
        )
    }

    /// `edge` of the stored loop moved by `steps` (back below zero): a 32nd of a beat of the
    /// track's grid each, 10 ms without one; the loop keeps a step at least.
    pub(super) fn move_loop_edge(&self, deck: usize, edge: Edge, steps: i32) -> AppResult<()> {
        let Some(region) = self.stored_loop(deck).and_then(|l| l.region) else { return Ok(()) };
        let grid = self.state.with_track(deck, |t| t.grid()).ok().flatten();
        let at = match edge {
            Edge::In => region.start_s,
            Edge::Out => region.end_s,
        };
        self.put_loop_edge(deck, edge, stepped(grid.as_ref(), at, f64::from(steps)))
    }

    /// `edge` of the stored loop put at `seconds`, on the quantize's steps if it is on: by the
    /// DJ's hand on the waveform.
    pub(super) fn set_loop_edge(&self, deck: usize, edge: Edge, seconds: f64) -> AppResult<()> {
        let snapped = self.snapped(deck, seconds);
        self.put_loop_edge(deck, edge, snapped)
    }

    /// `edge` of the stored loop at `at_s`, within the track and a step from the other one at
    /// least, the loop playing or not as it was.
    fn put_loop_edge(&self, deck: usize, edge: Edge, at_s: f64) -> AppResult<()> {
        let Some(looping) = self.stored_loop(deck) else { return Ok(()) };
        let Some(region) = looping.region else { return Ok(()) };
        let at_s = at_s.clamp(0.0, self.state.deck_status(deck)?.duration_s);
        let grid = self.state.with_track(deck, |t| t.grid()).ok().flatten();
        let region = match edge {
            Edge::In => {
                LoopRegion { start_s: at_s.min(stepped(grid.as_ref(), region.end_s, -1.0)), ..region }
            }
            Edge::Out => {
                LoopRegion { end_s: at_s.max(stepped(grid.as_ref(), region.start_s, 1.0)), ..region }
            }
        };
        transport::set_loop(self.state, deck, Some(region.start_s), Some(region.end_s), looping.active)
    }
}

/// `at_s` moved by so many steps of an edge of a loop.
fn stepped(grid: Option<&BeatGrid>, at_s: f64, steps: f64) -> f64 {
    match grid {
        Some(grid) => grid.time_of(grid.beats_at(at_s) + steps * EDGE_STEP_BEATS),
        None => at_s + steps * EDGE_STEP_S,
    }
}

impl Actions {
    /// `edge` of the loop stored on `deck` dragged to `seconds` on the waveform, in its turn;
    /// `reply` hears how it went.
    pub fn drag_loop_edge(&self, app: &AppHandle, deck: usize, edge: Edge, seconds: f64, reply: Reply) {
        self.by_hand(app, deck, DeckAction::LoopInMove, reply, move |hand| {
            hand.set_loop_edge(deck, edge, seconds)
        });
    }
}

#[cfg(test)]
mod tests {
    use crate::actions::bench::Bench;
    use prisme_actions::input::Input;
    use prisme_engine::LoopRegion;

    fn press(bench: &Bench, id: &str) {
        bench.press(id, 1.0).unwrap();
        bench.press(id, 0.0).unwrap();
        bench.run(0.01);
    }

    fn region(bench: &Bench, deck: usize) -> Option<(f64, f64)> {
        bench.status(deck).looping.region.map(|r: LoopRegion| (r.start_s, r.end_s))
    }

    /// A deck at 120 BPM playing a loop of four beats from the start, its tempo fader at +10 %.
    fn looping() -> Bench {
        let bench = Bench::new();
        bench.load(0, 60.0, Some(120.0));
        crate::actions::deck::set_pitch(&bench.state, 0, 1.1).unwrap();
        press(&bench, "deck1.loop.4");
        press(&bench, "deck1.play");
        bench.run(0.5);
        bench
    }

    #[test]
    fn a_loop_moves_by_the_beats_of_the_tracks_grid_whatever_its_tempo() {
        let bench = looping();
        press(&bench, "deck1.loop.move.forward");
        assert_eq!(region(&bench, 0), Some((0.5, 2.5)));
        bench.moved("DDJ", "deck1.loop.move", Input::Steps { steps: -3.0, step: None }).unwrap();
        bench.run(0.01);
        assert_eq!(region(&bench, 0), Some((-1.0, 1.0)));
        press(&bench, "deck1.loop.move.back");
        assert!(bench.status(0).looping.active, "playing as it was");
    }

    #[test]
    fn the_loop_played_again_stopped_and_its_edges_gone_to() {
        let bench = looping();
        press(&bench, "deck1.loop");
        assert!(!bench.status(0).looping.active);
        press(&bench, "deck1.loop.out.goto");
        assert!((bench.status(0).position_s - 2.0).abs() < 0.05, "playing on from there");
        press(&bench, "deck1.reloop.stop");
        let status = bench.status(0);
        assert!(status.looping.active && !status.playing);
        assert_eq!(status.position_s, 0.0);
        bench.at(0, 10.0);
        press(&bench, "deck1.loop.in.goto");
        assert_eq!(bench.status(0).position_s, 0.0);
    }

    #[test]
    fn an_edge_of_the_loop_moves_alone_finely_and_never_past_the_other() {
        let bench = looping();
        press(&bench, "deck1.loop.out.move.back");
        assert_eq!(region(&bench, 0), Some((0.0, 2.0 - 0.5 / 32.0)));
        bench.moved("DDJ", "deck1.loop.in.move", Input::Steps { steps: 4.0, step: None }).unwrap();
        bench.run(0.01);
        assert_eq!(region(&bench, 0), Some((4.0 * 0.5 / 32.0, 2.0 - 0.5 / 32.0)));
        assert!(bench.status(0).looping.active, "playing as it was");
    }

    #[test]
    fn the_end_of_a_loop_playing_moved_before_the_track_takes_it_back_in_phase() {
        let bench = looping();
        bench.state.update_preferences(|p| p.dj.quantize = false);
        bench.run(1.0);
        let at = bench.status(0).position_s;
        assert!(at > 1.0 && at < 2.0, "{at}");
        let hand = bench.performing(crate::actions::Source::Interface { confirmed: false });
        hand.set_loop_edge(0, super::Edge::Out, 1.0).unwrap();
        bench.run(0.01);
        let status = bench.status(0);
        assert!(status.looping.active);
        assert!(status.position_s < 1.0, "back in the loop: {}", status.position_s);
        hand.set_loop_edge(0, super::Edge::In, -3.0).unwrap();
        bench.run(0.01);
        assert_eq!(region(&bench, 0), Some((0.0, 1.0)), "never before the track");
    }

    #[test]
    fn an_edge_dragged_lands_on_the_quantize_steps() {
        let bench = looping();
        bench.state.update_preferences(|p| p.dj.quantize = false);
        let hand = bench.performing(crate::actions::Source::Interface { confirmed: false });
        hand.set_loop_edge(0, super::Edge::Out, 3.1).unwrap();
        bench.run(0.01);
        assert_eq!(region(&bench, 0), Some((0.0, 3.1)), "free without quantize");
        bench.state.update_preferences(|p| p.dj.quantize = true);
        hand.set_loop_edge(0, super::Edge::Out, 3.1).unwrap();
        bench.run(0.01);
        assert_eq!(region(&bench, 0), Some((0.0, 3.0)), "on the beat");
        hand.set_loop_edge(0, super::Edge::In, 5.0).unwrap();
        bench.run(0.01);
        assert_eq!(region(&bench, 0), Some((3.0 - 0.5 / 32.0, 3.0)), "a step before its end");
    }

    #[test]
    fn the_loop_keys_of_a_deck_with_no_loop_do_nothing() {
        let bench = Bench::new();
        bench.load(1, 60.0, Some(120.0));
        for id in
            ["deck2.reloop.stop", "deck2.loop.in.goto", "deck2.loop.move.forward", "deck2.loop.out.move.back"]
        {
            press(&bench, id);
        }
        assert!(bench.sent().is_empty());
        assert_eq!(region(&bench, 1), None);
    }
}

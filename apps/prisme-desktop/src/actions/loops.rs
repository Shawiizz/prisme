//! A deck's loops: set and left by its keys, the loop stored played again from its start with
//! the deck stopped, its edges gone to, moved by beats of the track's grid or by its own length,
//! or one of its edges alone, finely.

use super::{transport, Actions, Performing, Reply, Source};
use crate::error::AppResult;
use crate::state::{lock, AppState};
use prisme_actions::pads::plays_loop;
use prisme_actions::view::LoopEdge;
use prisme_control::{Beats, DeckAction, Target};
use prisme_engine::{BeatGrid, Command, DeckStatus, LoopRegion, LoopStatus};
use tauri::AppHandle;
use transport::LOOP_KEY_BEATS;

/// A step of an edge of a loop moved alone, in beats of the track's grid: fine enough to set it
/// on a sound off the beat.
const EDGE_STEP_BEATS: f64 = 1.0 / 32.0;
/// A step of an edge of a loop moved alone on a track without a grid (s).
const EDGE_STEP_S: f64 = 0.01;

/// How far a turn of a jog wheel moves the edge of a loop it adjusts (s): finer than it scratches.
const EDGE_TURN_S: f64 = 0.4;
/// How long a jog wheel keeps an edge it no longer moves (s), as on a CDJ.
const EDGE_KEPT_S: f64 = 10.0;
/// How far out of the track a loop moved is still in it (s): what its sums lose.
const OUT_OF_TRACK_S: f64 = 1e-3;

/// An edge of the loop a deck plays, moved by its jog wheel.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LoopAdjust {
    pub edge: LoopEdge,
    /// Where the wheel has taken it: the engine tells it a moment later.
    at_s: f64,
    /// When the wheel was given it, or last moved it, on Prisme's clock (s).
    moved_at_s: f64,
}

impl Performing<'_> {
    /// A loop key of `deck` pressed; none for the other keys. While the loop plays, IN or OUT of a
    /// controller with a jog wheel gives that edge to the wheel. The same key again, or any other
    /// loop key, gives the wheel back to the track, the edge staying where it was taken.
    pub(super) fn loop_key(&self, deck: usize, action: DeckAction) -> Option<AppResult<()>> {
        let adjusted = lock(&self.state.decks)[deck].loop_adjust.map(|adjust| adjust.edge);
        let edge = match action {
            DeckAction::LoopIn => Some(LoopEdge::In),
            DeckAction::LoopOut => Some(LoopEdge::Out),
            _ => None,
        };
        if let Some(edge) = edge.filter(|&edge| adjusted != Some(edge) && self.gives_edges(deck)) {
            return Some(self.adjust_loop(deck, edge, true));
        }
        let done = match edge {
            Some(_) if adjusted.is_some() => Ok(()),
            _ => self.loop_pressed(deck, action)?,
        };
        end_adjust(self.state, deck);
        Some(done)
    }

    /// Whether the edges of the loop of `deck` can go to a jog wheel of the controller asking: the
    /// loop plays, and one turns the deck.
    fn gives_edges(&self, deck: usize) -> bool {
        let Source::Controller(moved) = self.source() else { return false };
        let wheel = Target::Deck(deck, DeckAction::Jog);
        let turned = lock(&self.state.controllers)
            .mappings
            .iter()
            .any(|m| m.device == moved.device && m.target.target() == Some(&wheel));
        turned && self.state.deck_status(deck).is_ok_and(|status| status.looping.active)
    }

    fn loop_pressed(&self, deck: usize, action: DeckAction) -> Option<AppResult<()>> {
        let state = self.state;
        let send = |command| transport::send(state, deck, command);
        Some(match action {
            DeckAction::LoopIn => send(Command::LoopIn { deck }),
            DeckAction::LoopOut => send(Command::LoopOut { deck }),
            DeckAction::Reloop => send(Command::Reloop { deck }),
            DeckAction::LoopHalve => self.scale_loop(deck, 0.5),
            DeckAction::LoopDouble => self.scale_loop(deck, 2.0),
            DeckAction::LoopBeats(Beats(beats)) => self.loop_of(deck, beats),
            DeckAction::Loop => self.toggle_loop(deck, LOOP_KEY_BEATS),
            DeckAction::LoopSize => self.loop_of(deck, lock(&state.decks)[deck].size_beats),
            DeckAction::LoopClear => transport::set_loop(state, deck, None, None, false),
            DeckAction::ReloopStop => self.reloop_stopped(deck),
            DeckAction::LoopInGoto => self.to_loop_edge(deck, false),
            DeckAction::LoopOutGoto => self.to_loop_edge(deck, true),
            DeckAction::LoopMoveBack => self.move_loop_along(deck, -1.0),
            DeckAction::LoopMoveForward => self.move_loop_along(deck, 1.0),
            DeckAction::LoopInMoveBack => self.move_loop_edge(deck, LoopEdge::In, -1),
            DeckAction::LoopInMoveForward => self.move_loop_edge(deck, LoopEdge::In, 1),
            DeckAction::LoopOutMoveBack => self.move_loop_edge(deck, LoopEdge::Out, -1),
            DeckAction::LoopOutMoveForward => self.move_loop_edge(deck, LoopEdge::Out, 1),
            _ => return None,
        })
    }

    /// The loop `deck` plays `factor` times as long; none playing, the size the next one takes.
    fn scale_loop(&self, deck: usize, factor: f64) -> AppResult<()> {
        if self.state.deck_status(deck).is_ok_and(|status| status.looping.active) {
            transport::send(self.state, deck, Command::ScaleLoop { deck, factor })
        } else {
            super::deck::scale_size(self.state, deck, factor)
        }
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

    /// The beat grid of the track on `deck`, if it has one.
    fn grid(&self, deck: usize) -> Option<BeatGrid> {
        self.state.with_track(deck, |t| t.grid()).ok().flatten()
    }

    /// The stored loop put at `region`, playing or not as it was.
    fn put_loop(&self, deck: usize, looping: LoopStatus, region: LoopRegion) -> AppResult<()> {
        transport::set_loop(self.state, deck, Some(region.start_s), Some(region.end_s), looping.active)
    }

    /// The stored loop moved by `beats` of the track's grid (back below zero): nothing without a
    /// grid.
    pub(super) fn move_loop(&self, deck: usize, beats: i32) -> AppResult<()> {
        let Some(looping) = self.stored_loop(deck) else { return Ok(()) };
        let (Some(region), Some(grid)) = (looping.region, self.grid(deck)) else { return Ok(()) };
        self.put_loop(deck, looping, moved_on(&grid, region, f64::from(beats)))
    }

    /// The stored loop moved by its own length, ahead or back (`way`, 1 or -1), if it stays in the
    /// track: by its beats, whatever the tempo there, or by its seconds without a grid.
    fn move_loop_along(&self, deck: usize, way: f64) -> AppResult<()> {
        let Some(looping) = self.stored_loop(deck) else { return Ok(()) };
        let Some(region) = looping.region else { return Ok(()) };
        let moved = match self.grid(deck) {
            Some(grid) => {
                let beats = grid.beats_at(region.end_s) - grid.beats_at(region.start_s);
                moved_on(&grid, region, way * beats)
            }
            None => region.shifted(way * region.length_s()),
        };
        let end_s = self.state.deck_status(deck)?.duration_s;
        if moved.start_s < -OUT_OF_TRACK_S || moved.end_s > end_s + OUT_OF_TRACK_S {
            return Ok(());
        }
        self.put_loop(deck, looping, moved)
    }

    /// `edge` of the stored loop moved by `steps` (back below zero): a 32nd of a beat of the
    /// track's grid each, 10 ms without one; the loop keeps a step at least.
    pub(super) fn move_loop_edge(&self, deck: usize, edge: LoopEdge, steps: i32) -> AppResult<()> {
        end_adjust(self.state, deck);
        let Some(region) = self.stored_loop(deck).and_then(|l| l.region) else { return Ok(()) };
        let grid = self.grid(deck);
        self.put_loop_edge(deck, edge, stepped(grid.as_ref(), edge_of(region, edge), f64::from(steps)))
            .map(drop)
    }

    /// The jog wheel of `deck` moves `edge` of the loop it plays from now on, or no more (`on`).
    pub(super) fn adjust_loop(&self, deck: usize, edge: LoopEdge, on: bool) -> AppResult<()> {
        let playing = self.stored_loop(deck).filter(|l| on && l.active).and_then(|l| l.region);
        let moved_at_s = self.actions.now_s();
        let adjust = playing.map(|region| LoopAdjust { edge, at_s: edge_of(region, edge), moved_at_s });
        lock(&self.state.decks)[deck].loop_adjust = adjust;
        Ok(())
    }

    /// The jog wheel of `deck`, which moves an edge of its loop, turned by `turns`.
    pub(super) fn turn_loop_edge(&self, deck: usize, adjust: LoopAdjust, turns: f64) -> AppResult<()> {
        let at_s = self.put_loop_edge(deck, adjust.edge, adjust.at_s + turns * EDGE_TURN_S)?;
        let moved_at_s = self.actions.now_s();
        lock(&self.state.decks)[deck].loop_adjust = Some(LoopAdjust { at_s, moved_at_s, ..adjust });
        Ok(())
    }

    /// `edge` of the stored loop put at `seconds`, on the quantize's steps if it is on: by the
    /// DJ's hand on the waveform.
    pub(super) fn set_loop_edge(&self, deck: usize, edge: LoopEdge, seconds: f64) -> AppResult<()> {
        end_adjust(self.state, deck);
        let snapped = self.snapped(deck, seconds);
        self.put_loop_edge(deck, edge, snapped).map(drop)
    }

    /// `edge` of the stored loop at `at_s`, within the track and a step from the other one at
    /// least, the loop playing or not as it was. Where it is put.
    fn put_loop_edge(&self, deck: usize, edge: LoopEdge, at_s: f64) -> AppResult<f64> {
        let Some(looping) = self.stored_loop(deck) else { return Ok(at_s) };
        let Some(region) = looping.region else { return Ok(at_s) };
        let at_s = at_s.clamp(0.0, self.state.deck_status(deck)?.duration_s);
        let grid = self.grid(deck);
        let region = match edge {
            LoopEdge::In => {
                LoopRegion { start_s: at_s.min(stepped(grid.as_ref(), region.end_s, -1.0)), ..region }
            }
            LoopEdge::Out => {
                LoopRegion { end_s: at_s.max(stepped(grid.as_ref(), region.start_s, 1.0)), ..region }
            }
        };
        self.put_loop(deck, looping, region)?;
        Ok(edge_of(region, edge))
    }
}

/// The jog wheel of `deck` moves the edge of no loop any more.
fn end_adjust(state: &AppState, deck: usize) {
    if lock(&state.decks)[deck].loop_adjust.is_some() {
        lock(&state.decks)[deck].loop_adjust = None;
    }
}

/// Gives back to its track, `now_s` on Prisme's clock, each jog wheel that keeps the edge of a
/// loop that plays no more, or that it has not moved for a while.
pub fn end_idle_adjusts(state: &AppState, decks: &[DeckStatus], now_s: f64) {
    for (deck, status) in decks.iter().enumerate() {
        let adjust = lock(&state.decks)[deck].loop_adjust;
        if adjust.is_some_and(|a| !status.looping.active || now_s - a.moved_at_s > EDGE_KEPT_S) {
            end_adjust(state, deck);
        }
    }
}

fn edge_of(region: LoopRegion, edge: LoopEdge) -> f64 {
    match edge {
        LoopEdge::In => region.start_s,
        LoopEdge::Out => region.end_s,
    }
}

/// `region` moved by so many beats of `grid`.
fn moved_on(grid: &BeatGrid, region: LoopRegion, beats: f64) -> LoopRegion {
    let moved = |s: f64| grid.time_of(grid.beats_at(s) + beats);
    LoopRegion { start_s: moved(region.start_s), end_s: moved(region.end_s) }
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
    pub fn drag_loop_edge(&self, app: &AppHandle, deck: usize, edge: LoopEdge, seconds: f64, reply: Reply) {
        self.by_hand(app, deck, DeckAction::LoopInMove, reply, move |hand| {
            hand.set_loop_edge(deck, edge, seconds)
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::bench::Bench;
    use prisme_actions::input::Input;
    use prisme_control::{Control, Mapping, ProfileControl};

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
        let step = |steps| {
            bench.moved("DDJ", "deck1.loop.move", Input::Steps { steps, step: None }).unwrap();
            bench.run(0.01);
        };
        step(1.0);
        assert_eq!(region(&bench, 0), Some((0.5, 2.5)));
        step(-3.0);
        assert_eq!(region(&bench, 0), Some((-1.0, 1.0)));
        assert!(bench.status(0).looping.active, "playing as it was");
    }

    #[test]
    fn a_loop_key_moves_the_loop_by_its_length_the_track_along_with_it() {
        let bench = looping();
        let before = bench.status(0).position_s;
        press(&bench, "deck1.loop.move.forward");
        assert_eq!(region(&bench, 0), Some((2.0, 4.0)));
        let status = bench.status(0);
        assert!(status.looping.active, "playing as it was");
        assert!((status.position_s - before - 2.0).abs() < 0.05, "in phase: {}", status.position_s);
        press(&bench, "deck1.loop.halve");
        press(&bench, "deck1.loop.move.forward");
        assert_eq!(region(&bench, 0), Some((3.0, 4.0)), "of two beats now");
        for _ in 0..5 {
            press(&bench, "deck1.loop.move.back");
        }
        assert_eq!(region(&bench, 0), Some((0.0, 1.0)), "never before the track");
        crate::actions::transport::set_loop(&bench.state, 0, Some(57.0), Some(59.0), true).unwrap();
        bench.run(0.01);
        press(&bench, "deck1.loop.move.forward");
        assert_eq!(region(&bench, 0), Some((57.0, 59.0)), "nor past its end");
    }

    #[test]
    fn a_loop_halved_or_doubled_is_the_one_playing_else_the_next_one() {
        let bench = looping();
        let size = || crate::state::lock(&bench.state.decks)[0].size_beats;
        let (chosen, before) = (size(), region(&bench, 0).unwrap());
        press(&bench, "deck1.loop.halve");
        assert_eq!(region(&bench, 0), Some((before.0, (before.0 + before.1) / 2.0)));
        assert_eq!(size(), chosen);
        press(&bench, "deck1.reloop");
        assert!(!bench.status(0).looping.active);
        press(&bench, "deck1.loop.double");
        assert_eq!(size(), chosen * 2.0);
    }

    #[test]
    fn without_a_grid_a_loop_moves_by_its_length_all_the_same() {
        let bench = Bench::new();
        bench.load(0, 60.0, None);
        crate::actions::transport::set_loop(&bench.state, 0, Some(10.0), Some(13.0), true).unwrap();
        bench.run(0.01);
        press(&bench, "deck1.loop.move.back");
        assert_eq!(region(&bench, 0), Some((7.0, 10.0)));
    }

    /// The controller `DDJ` of the bench has a jog wheel on deck A.
    fn with_a_wheel(bench: &Bench) {
        let (control, target) = (Control::control_change(0, 34), "deck1.jog".into());
        let wheel = ProfileControl { control, target, ..Default::default() };
        bench.state.controllers.change(|c| c.mappings.push(Mapping::new("DDJ", wheel)));
    }

    fn adjusted(bench: &Bench) -> Option<LoopEdge> {
        bench.view().decks[0].loop_adjusted
    }

    #[test]
    fn in_and_out_give_their_edge_to_the_jog_wheel_while_the_loop_plays() {
        let bench = looping();
        with_a_wheel(&bench);
        press(&bench, "deck1.loop.out");
        assert_eq!(adjusted(&bench), Some(LoopEdge::Out));
        bench.moved("DDJ", "deck1.jog", Input::Steps { steps: 180.0, step: None }).unwrap();
        bench.run(0.01);
        assert_eq!(region(&bench, 0), Some((0.0, 2.1)), "a quarter turn");
        press(&bench, "deck1.loop.in");
        assert_eq!(adjusted(&bench), Some(LoopEdge::In), "the other edge at once");
        press(&bench, "deck1.loop.in");
        assert_eq!(adjusted(&bench), None);
        assert_eq!(region(&bench, 0), Some((0.0, 2.1)), "each stays where it was taken");

        press(&bench, "deck1.loop");
        press(&bench, "deck1.loop.in");
        assert_eq!(adjusted(&bench), None);
        assert!(bench.status(0).looping.loop_in_s.is_some(), "the start of the next loop, none playing");
    }

    #[test]
    fn a_controller_without_a_wheel_and_the_screen_end_the_loop_where_the_track_is() {
        let bench = looping();
        press(&bench, "deck1.loop.out");
        assert_eq!((adjusted(&bench), region(&bench, 0)), (None, Some((0.0, 0.5))));
        press(&bench, "deck1.loop.4");
        bench.run(1.0);
        with_a_wheel(&bench);
        let screen = Source::Interface { confirmed: false };
        bench.perform("deck1.loop.out", Input::Value(1.0), screen).unwrap();
        assert_eq!(adjusted(&bench), None);
    }

    #[test]
    fn an_edge_left_alone_or_whose_loop_ends_gives_the_wheel_back() {
        let bench = looping();
        with_a_wheel(&bench);
        let idle = |later_s: f64| {
            end_idle_adjusts(&bench.state, &bench.view().status.decks, bench.actions.now_s() + later_s)
        };
        press(&bench, "deck1.loop.out");
        idle(EDGE_KEPT_S - 1.0);
        assert_eq!(adjusted(&bench), Some(LoopEdge::Out));
        idle(EDGE_KEPT_S + 1.0);
        assert_eq!(adjusted(&bench), None);
        press(&bench, "deck1.loop.out");
        bench.state.send_if_running(Command::ExitLoop { deck: 0 }).unwrap();
        bench.run(0.01);
        idle(0.0);
        assert_eq!(adjusted(&bench), None);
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
        hand.set_loop_edge(0, super::LoopEdge::Out, 1.0).unwrap();
        bench.run(0.01);
        let status = bench.status(0);
        assert!(status.looping.active);
        assert!(status.position_s < 1.0, "back in the loop: {}", status.position_s);
        hand.set_loop_edge(0, super::LoopEdge::In, -3.0).unwrap();
        bench.run(0.01);
        assert_eq!(region(&bench, 0), Some((0.0, 1.0)), "never before the track");
    }

    #[test]
    fn an_edge_dragged_lands_on_the_quantize_steps() {
        let bench = looping();
        bench.state.update_preferences(|p| p.dj.quantize = false);
        let hand = bench.performing(crate::actions::Source::Interface { confirmed: false });
        hand.set_loop_edge(0, super::LoopEdge::Out, 3.1).unwrap();
        bench.run(0.01);
        assert_eq!(region(&bench, 0), Some((0.0, 3.1)), "free without quantize");
        bench.state.update_preferences(|p| p.dj.quantize = true);
        hand.set_loop_edge(0, super::LoopEdge::Out, 3.1).unwrap();
        bench.run(0.01);
        assert_eq!(region(&bench, 0), Some((0.0, 3.0)), "on the beat");
        hand.set_loop_edge(0, super::LoopEdge::In, 5.0).unwrap();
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

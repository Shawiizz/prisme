//! A deck's performance pads held: a roll, a slice of its slicer, a fader cut, an effect; of the
//! rolls, the slices or the cuts held, the last pressed plays, and the one before once it is let
//! go.

use super::{transport, Performing};
use crate::error::AppResult;
use crate::state::AppState;
use prisme_actions::engine_pad_effect;
use prisme_actions::pads::{slice_at, CUT_BEATS};
use prisme_control::{Beats, PAD_FX};
use prisme_engine::{BeatGrid, Command, LoopRegion};

/// Where the track on `deck` is (under a loop or a roll, where it would be), its grid, and how
/// long a beat lasts there: none without a track or a grid.
struct Place {
    at_s: f64,
    grid: BeatGrid,
    beat_s: f64,
}

fn place(state: &AppState, deck: usize) -> Option<Place> {
    let grid = state.with_track(deck, |t| t.grid()).ok().flatten()?;
    let status = state.deck_status(deck).ok().filter(|s| s.loaded)?;
    let at_s = status.slip_position_s.unwrap_or(status.position_s);
    Some(Place { at_s, beat_s: grid.beat_period_s_at(at_s), grid })
}

impl Place {
    /// Where a slicer put here starts: the bar the track is in.
    fn bar_start(&self) -> f64 {
        self.grid.bar_start_s(self.at_s)
    }
}

impl Performing<'_> {
    /// A roll of `beats` while `held`; the last let go, the track plays on where it would be.
    pub(super) fn roll(&self, deck: usize, beats: Beats, held: bool) -> AppResult<()> {
        let press = |held| self.perform_state().decks[deck].rolls.press(beats, held);
        let (before, now) = press(held);
        if before == now {
            return Ok(());
        }
        let command = Command::LoopRoll { deck, beats: now.map(|Beats(beats)| beats) };
        let sent = transport::send(self.state, deck, command);
        if sent.is_err() {
            press(false);
        }
        sent
    }

    /// The effect of pad `pad` played on the deck while `held`.
    pub(super) fn pad_fx(&self, deck: usize, pad: usize, held: bool) -> AppResult<()> {
        let effect = PAD_FX[pad];
        match (engine_pad_effect(effect), effect.beats) {
            (None, Some(beats)) => self.roll(deck, Beats(beats), held),
            (effect, _) => {
                let effect = effect.filter(|_| held);
                transport::send(self.state, deck, Command::SetPadFx { deck, pad, effect })
            }
        }
    }

    /// Slice `slice` of the slicer played round and round while `held`, the track going on
    /// underneath. A slicer the track has left is put on the bar it is in at the first press.
    pub(super) fn slice(&self, deck: usize, slice: usize, held: bool) -> AppResult<()> {
        let place = place(self.state, deck);
        let region = {
            let mut perform = self.perform_state();
            let mut memory = self.memory();
            let slices = &mut memory.decks[deck].slices;
            if let Some(place) = place.as_ref().filter(|_| held && slices.acting().is_none()) {
                let start = perform.decks[deck].slicer;
                if start.is_none_or(|start| slice_at(start, place.at_s, place.beat_s).is_none()) {
                    perform.decks[deck].slicer = Some(place.bar_start());
                }
            }
            let (before, now) = slices.press(slice, held);
            if before == now {
                return Ok(());
            }
            let slicer = perform.decks[deck].slicer.zip(place.map(|p| p.beat_s));
            now.zip(slicer).map(|(slice, (start_s, beat_s))| {
                let start_s = start_s + slice as f64 * beat_s;
                LoopRegion { start_s, end_s: start_s + beat_s }
            })
        };
        transport::send(self.state, deck, Command::Slice { deck, region })
    }

    /// The deck cut on the beats of fader cut `cut` while `held`.
    pub(super) fn cut(&self, deck: usize, cut: usize, held: bool) -> AppResult<()> {
        let (before, now) = self.perform_state().decks[deck].cuts.press(cut, held);
        if before == now {
            return Ok(());
        }
        let beats = now.map(|cut| CUT_BEATS[cut]);
        transport::send(self.state, deck, Command::FaderCut { deck, beats })
    }
}

#[cfg(test)]
mod tests {
    use crate::actions::bench::Bench;
    use crate::state::lock;
    use prisme_control::Beats;
    use prisme_engine::{Command, LoopRegion, PadEffect, PadKind};

    fn hold(bench: &Bench, id: &str, held: bool) {
        bench.press(id, if held { 1.0 } else { 0.0 }).unwrap();
    }

    #[test]
    fn a_roll_plays_while_held_named_by_its_place_or_its_length() {
        let bench = Bench::new();
        let roll = |deck: usize| lock(&bench.state.perform).decks[deck].rolls.acting();
        hold(&bench, "deck1.roll4", true);
        assert_eq!(roll(0), Some(Beats(0.5)));
        hold(&bench, "deck1.roll4", false);
        hold(&bench, "deck2.roll.2", true);
        assert_eq!(roll(1), Some(Beats(2.0)));
        hold(&bench, "deck2.roll.2", false);
        assert_eq!(roll(1), None);
        assert!(matches!(
            bench.sent()[..],
            [
                Command::LoopRoll { deck: 0, beats: Some(0.5) },
                Command::LoopRoll { deck: 0, beats: None },
                Command::LoopRoll { deck: 1, beats: Some(2.0) },
                Command::LoopRoll { deck: 1, beats: None },
            ]
        ));
    }

    #[test]
    fn two_rolls_held_the_last_plays_and_letting_it_go_plays_the_first() {
        let bench = Bench::new();
        hold(&bench, "deck1.roll.0.5", true);
        hold(&bench, "deck1.padfx17", true);
        hold(&bench, "deck1.padfx17", false);
        hold(&bench, "deck1.roll.0.5", false);
        let rolls: Vec<Option<f64>> = bench
            .sent()
            .into_iter()
            .filter_map(|c| match c {
                Command::LoopRoll { deck: 0, beats } => Some(beats),
                _ => None,
            })
            .collect();
        assert_eq!(rolls, [Some(0.5), Some(0.0625), Some(0.5), None]);
    }

    #[test]
    fn a_pad_of_effects_plays_its_own_while_held() {
        let bench = Bench::new();
        hold(&bench, "deck2.padfx8", true);
        hold(&bench, "deck2.padfx8", false);
        let echo = PadEffect { kind: PadKind::EchoOut, beats: 0.5, level: 1.0, value: 0.0 };
        assert!(matches!(
            bench.sent()[..],
            [
                Command::SetPadFx { deck: 1, pad: 7, effect: Some(effect) },
                Command::SetPadFx { deck: 1, pad: 7, effect: None },
            ] if effect == echo
        ));
    }

    /// The slices the engine was told to play since last asked, by their start.
    fn slices(bench: &Bench) -> Vec<Option<f64>> {
        bench
            .sent()
            .into_iter()
            .filter_map(|c| match c {
                Command::Slice { region, .. } => Some(region.map(|r: LoopRegion| r.start_s)),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn two_slices_held_the_last_plays_and_letting_it_go_plays_the_first() {
        let bench = Bench::new();
        // 120 BPM: a beat of half a second, a bar of two
        bench.load(0, 60.0, Some(120.0));
        bench.at(0, 5.3);
        hold(&bench, "deck1.slice2", true);
        assert_eq!(lock(&bench.state.perform).decks[0].slicer, Some(4.0), "on the bar the track is in");
        hold(&bench, "deck1.slice5", true);
        hold(&bench, "deck1.slice5", false);
        hold(&bench, "deck1.slice2", false);
        assert_eq!(slices(&bench), [Some(4.5), Some(6.0), Some(4.5), None]);
    }

    #[test]
    fn the_slicer_stays_while_the_track_is_in_it_and_follows_it_once_it_left() {
        let bench = Bench::new();
        bench.load(0, 60.0, Some(120.0));
        lock(&bench.state.perform).decks[0].slicer = Some(0.0);
        assert_eq!(lock(&bench.state.perform).decks[0].slicer, Some(0.0));
        bench.at(0, 3.0);
        let before = bench.state.revision();
        hold(&bench, "deck1.slice1", true);
        hold(&bench, "deck1.slice1", false);
        assert_eq!(lock(&bench.state.perform).decks[0].slicer, Some(0.0), "within its eight beats");
        assert_eq!(bench.state.moved_since(before), [], "the slices held are not shown");
        bench.at(0, 9.0);
        hold(&bench, "deck1.slice1", true);
        assert_eq!(lock(&bench.state.perform).decks[0].slicer, Some(8.0));
    }

    #[test]
    fn what_the_pads_hold_lights_them_on_the_screen() {
        let bench = Bench::new();
        hold(&bench, "deck2.cut2", true);
        hold(&bench, "deck2.roll.1", true);
        let pads = prisme_actions::pads::Pads::of(&bench.view(), 1);
        assert_eq!((pads.cut.lit, pads.roll.lit), (1 << 1, 1 << 4));
    }

    #[test]
    fn two_cuts_held_the_last_cuts_and_letting_it_go_the_first_cuts_again() {
        let bench = Bench::new();
        hold(&bench, "deck2.cut1", true);
        hold(&bench, "deck2.cut3", true);
        assert_eq!(lock(&bench.state.perform).decks[1].cuts.acting(), Some(2));
        hold(&bench, "deck2.cut3", false);
        hold(&bench, "deck2.cut1", false);
        let cuts: Vec<Option<f64>> = bench
            .sent()
            .into_iter()
            .filter_map(|c| match c {
                Command::FaderCut { deck: 1, beats } => Some(beats),
                _ => None,
            })
            .collect();
        assert_eq!(cuts, [Some(0.0625), Some(0.25), Some(0.0625), None]);
    }
}

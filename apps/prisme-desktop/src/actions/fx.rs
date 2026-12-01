//! The chains of beat effects, a deck's and the unit's of the software mixer: each slot's
//! effect and settings, the chain on or off; a deck's on the part of its track chosen, the slot
//! its three knobs are focused on and the one the screen shows; what the unit is played on.

use super::Performing;
use crate::dto::{FxDto, SeparationDto};
use crate::error::{AppError, AppResult};
use crate::state::{lock, AppState};
use prisme_actions::engine_effect;
use prisme_actions::position::fx_knob;
use prisme_actions::stems::effect_parts;
use prisme_control::{DeckAction, Effect, StemPart, UnitOn};
use prisme_engine::{Chain, Command, FX_SLOTS, MAX_DECKS};

/// Slot `slot` of `chain` as the backend keeps it.
pub fn slot(state: &AppState, chain: Chain, slot: usize) -> FxDto {
    match chain {
        Chain::Deck(deck) => lock(&state.decks)[deck].fx.slots[slot],
        Chain::Unit => lock(&state.unit).slots[slot],
    }
}

/// Changes a slot of `chain` as the backend keeps it, then sends `command` to the engine.
fn set_slot(
    state: &AppState,
    chain: Chain,
    slot: usize,
    change: impl FnOnce(&mut FxDto),
    command: Command,
) -> AppResult<()> {
    check_fx_slot(slot)?;
    match chain {
        Chain::Deck(deck) => state.set_deck(deck, |d| change(&mut d.fx.slots[slot]), command),
        Chain::Unit => state.set_unit(|u| change(&mut u.slots[slot]), command),
    }
}

pub fn set_fx_enabled(state: &AppState, chain: Chain, slot: usize, enabled: bool) -> AppResult<()> {
    set_slot(state, chain, slot, |fx| fx.enabled = enabled, Command::SetFxEnabled { chain, slot, enabled })
}

/// Another effect in the slot, on or off as it was.
pub fn set_fx(state: &AppState, chain: Chain, slot: usize, kind: Effect) -> AppResult<()> {
    let command = Command::SetFx { chain, slot, kind: engine_effect(kind) };
    set_slot(state, chain, slot, |fx| fx.kind = kind, command)
}

/// The level of the slot's effect, 0..1.
pub fn set_fx_mix(state: &AppState, chain: Chain, slot: usize, mix: f32) -> AppResult<()> {
    set_slot(state, chain, slot, |fx| fx.mix = mix, Command::SetFxMix { chain, slot, mix })
}

/// The slot's main knob, 0..1.
pub fn set_fx_amount(state: &AppState, chain: Chain, slot: usize, amount: f32) -> AppResult<()> {
    set_slot(state, chain, slot, |fx| fx.amount = amount, Command::SetFxAmount { chain, slot, amount })
}

/// The slot's second knob, 0..1.
pub fn set_fx_param2(state: &AppState, chain: Chain, slot: usize, param2: f32) -> AppResult<()> {
    set_slot(state, chain, slot, |fx| fx.param2 = param2, Command::SetFxParam2 { chain, slot, param2 })
}

/// The slot's period in beats.
pub fn set_fx_beats(state: &AppState, chain: Chain, slot: usize, beats: f32) -> AppResult<()> {
    set_slot(state, chain, slot, |fx| fx.beats = beats, Command::SetFxBeats { chain, slot, beats })
}

/// The whole chain on or off, each slot keeping its own switch.
pub fn set_fx_chain_enabled(state: &AppState, chain: Chain, enabled: bool) -> AppResult<()> {
    let command = Command::SetFxChainEnabled { chain, enabled };
    match chain {
        Chain::Deck(deck) => state.set_deck(deck, |d| d.fx.enabled = enabled, command),
        Chain::Unit => state.set_unit(|u| u.enabled = enabled, command),
    }
}

/// The unit of effects played on `on`, or no more: on the master instead of any deck, as a
/// mixer's selector puts it, on a deck instead of the master.
pub fn set_unit_on(state: &AppState, on: UnitOn, played: bool) -> AppResult<()> {
    let mut unit = *lock(&state.unit);
    match on {
        UnitOn::Master => {
            unit.master = played;
            if played {
                unit.decks = [false; MAX_DECKS];
            }
        }
        UnitOn::Deck(deck) => {
            AppState::deck_exists(deck)?;
            unit.decks[deck] = played;
            unit.master &= !played;
        }
    }
    state.set_unit(|u| *u = unit, Command::SetUnitTo { to: unit.to() })
}

/// The part of the track the chain of `deck` is on, where separated (`None`: the whole deck).
pub fn set_fx_part(state: &AppState, deck: usize, part: Option<StemPart>) -> AppResult<()> {
    state.set_deck(deck, |d| d.fx.part = part, Command::SetFxParts { deck, parts: effect_parts(part) })
}

/// The chain of `deck` on the next part of its track it can be on (as the track is separated),
/// after the last on the whole deck again.
pub fn next_fx_part(state: &AppState, deck: usize) -> AppResult<()> {
    let separation = state.with_track(deck, |t| t.separation()).unwrap_or(SeparationDto::None);
    let parts = separation.parts();
    let next = match lock(&state.decks)[deck].fx.part {
        None => parts.first(),
        Some(part) => parts.iter().position(|&p| p == part).and_then(|at| parts.get(at + 1)),
    };
    set_fx_part(state, deck, next.copied())
}

/// The effect `step` places after the slot's (before it, negative), on or off as it was.
pub(super) fn cycle_fx(state: &AppState, chain: Chain, slot: usize, step: isize) -> AppResult<()> {
    let effect = self::slot(state, chain, slot).kind;
    let at = Effect::NAMED.iter().position(|e| *e == effect).unwrap_or(0) as isize;
    let next = Effect::NAMED[(at + step).rem_euclid(Effect::NAMED.len() as isize) as usize];
    set_fx(state, chain, slot, next)
}

/// The slot off and as new: an echo, its knobs as they start.
pub fn clear_fx(state: &AppState, chain: Chain, slot: usize) -> AppResult<()> {
    set_slot(state, chain, slot, |fx| *fx = FxDto::default(), Command::ClearFx { chain, slot })
}

/// `effect` put in the slot and on; pressed again while it plays, the slot cleared.
pub(super) fn press_fx(state: &AppState, chain: Chain, slot: usize, effect: Effect) -> AppResult<()> {
    let fx = self::slot(state, chain, slot);
    if fx.kind == effect && fx.enabled {
        return clear_fx(state, chain, slot);
    }
    if fx.kind != effect {
        set_fx(state, chain, slot, effect)?;
    }
    set_fx_enabled(state, chain, slot, true)
}

impl Performing<'_> {
    /// Slot `slot` of the chain of `deck` focused on the three knobs, or let go of.
    pub(super) fn focus_fx(&self, deck: usize, slot: usize) -> AppResult<()> {
        let deck = &mut self.perform_state().decks[deck];
        deck.fx_focus = if deck.fx_focus == Some(slot) { None } else { Some(slot) };
        deck.fx_shown = deck.fx_focus.unwrap_or(deck.fx_shown);
        Ok(())
    }

    /// The fader knob `knob` of the chain of `deck` turns (see `position::fx_knob`).
    pub(super) fn fx_knob(&self, deck: usize, knob: usize) -> DeckAction {
        fx_knob(knob, self.perform_state().decks[deck].fx_focus)
    }
}

/// The slot of the chain of `deck` the screen's pads and knobs act on.
pub fn show_fx_slot(state: &AppState, deck: usize, slot: usize) -> AppResult<()> {
    AppState::deck_exists(deck)?;
    check_fx_slot(slot)?;
    lock(&state.perform).decks[deck].fx_shown = slot;
    Ok(())
}

/// Whether a chain has the slot `slot` (from 0).
fn check_fx_slot(slot: usize) -> AppResult<()> {
    if slot < FX_SLOTS {
        Ok(())
    } else {
        Err(AppError::Other(format!("no effect slot {}", slot + 1)))
    }
}

#[cfg(test)]
mod tests {
    use crate::actions::bench::Bench;
    use crate::actions::Source;
    use crate::state::lock;
    use prisme_actions::input::Input;
    use prisme_control::Effect;

    fn press(bench: &Bench, id: &str) {
        bench.press(id, 1.0).unwrap();
        bench.press(id, 0.0).unwrap();
    }

    #[test]
    fn the_screen_shows_the_slot_chosen_there_or_focused_last() {
        let bench = Bench::new();
        let shown = || lock(&bench.state.perform).decks[1].fx_shown;
        super::show_fx_slot(&bench.state, 1, 2).unwrap();
        assert_eq!(shown(), 2);
        press(&bench, "deck2.fx2.focus");
        assert_eq!(shown(), 1);
        press(&bench, "deck2.fx2.focus");
        assert_eq!(shown(), 1, "the focus let go keeps the slot shown");
        assert!(super::show_fx_slot(&bench.state, 1, 9).is_err());
    }

    fn set(bench: &Bench, id: &str, value: f32) {
        bench.perform(id, Input::Value(value), Source::Interface { confirmed: false }).unwrap();
    }

    #[test]
    fn the_three_knobs_turn_the_amounts_or_the_focused_effect() {
        let bench = Bench::new();
        let slots = || lock(&bench.state.decks)[0].fx.slots;
        for (id, amount) in [("deck1.fx.amount", 0.1), ("deck1.fx2.amount", 0.2), ("deck1.fx3.amount", 0.3)] {
            set(&bench, id, amount);
        }
        let knobs = |bench: &Bench| [1, 2, 3].map(|k| bench.position(&format!("deck1.fx.knob{k}")).unwrap());
        assert_eq!(knobs(&bench), [0.1, 0.2, 0.3]);
        set(&bench, "deck1.fx.knob3", 0.9);
        assert_eq!(slots()[2].amount, 0.9);

        press(&bench, "deck1.fx2.focus");
        set(&bench, "deck1.fx.knob1", 0.6);
        set(&bench, "deck1.fx.knob2", 0.8);
        set(&bench, "deck1.fx.knob3", 0.0);
        let focused = slots()[1];
        assert_eq!((focused.amount, focused.param2, focused.beats), (0.6, 0.8, 0.125));
        assert_eq!(slots()[0].amount, 0.1);
        assert_eq!(knobs(&bench)[2], 0.0);

        press(&bench, "deck1.fx2.focus");
        assert_eq!(knobs(&bench)[1], 0.6, "let go: the amounts again");

        press(&bench, "deck1.fx3.focus");
        set(&bench, "deck1.fx.knob3", 0.2);
        assert_eq!(slots()[2].beats, 0.25);
        assert_eq!(knobs(&bench)[2], 0.2, "the period's own memory");
        crate::actions::fx::set_fx_beats(&bench.state, prisme_engine::Chain::Deck(0), 2, 2.0).unwrap();
        assert!((knobs(&bench)[2] - 4.5 / 7.0).abs() < 1e-6, "changed elsewhere");
    }

    #[test]
    fn a_controllers_knob_picks_the_focused_setting_up() {
        let bench = Bench::new();
        set(&bench, "deck1.fx2.param2", 0.9);
        bench.press("deck1.fx.knob2", 0.2).unwrap();
        bench.press("deck1.fx.knob2", 0.4).unwrap();
        press(&bench, "deck1.fx2.focus");
        bench.press("deck1.fx.knob2", 0.5).unwrap();
        assert_eq!(lock(&bench.state.decks)[0].fx.slots[1].param2, 0.9, "not picked up yet");
        bench.press("deck1.fx.knob2", 0.95).unwrap();
        assert_eq!(lock(&bench.state.decks)[0].fx.slots[1].param2, 0.95);
    }

    #[test]
    fn an_effect_key_puts_it_on_and_off_and_the_next_keys_go_round() {
        let bench = Bench::new();
        let slot = || lock(&bench.state.decks)[1].fx.slots[2];
        press(&bench, "deck2.fx3.reverb");
        set(&bench, "deck2.fx3.param2", 0.9);
        assert_eq!((slot().kind, slot().enabled), (Effect::Reverb, true));
        press(&bench, "deck2.fx3.reverb");
        assert_eq!(slot(), Default::default(), "pressed again: off and as new");
        press(&bench, "deck2.fx3.reverb");
        press(&bench, "deck2.fx3.off");
        assert_eq!(slot().kind, Effect::Reverb, "switched off: kept");
        press(&bench, "deck2.fx3.previous");
        press(&bench, "deck2.fx3.previous");
        press(&bench, "deck2.fx3.previous");
        assert_eq!(slot().kind, Effect::Bitcrusher, "round past the first");
        assert!(!slot().enabled, "on or off as it was");
        press(&bench, "deck2.fx3.next");
        assert_eq!(slot().kind, Effect::Echo);
    }

    #[test]
    fn the_focus_goes_from_slot_to_slot_and_reaches_the_interface() {
        let bench = Bench::new();
        press(&bench, "deck1.fx3.focus");
        press(&bench, "deck1.fx.focus");
        assert_eq!(lock(&bench.state.perform).decks[0].fx_focus, Some(0));
        let pads =
            crate::dto::ControlStateDto::of(&bench.state, &bench.view(), [crate::state::Section::Perform])
                .perform;
        assert_eq!(pads.unwrap()[0].fx_focus, Some(0));
        press(&bench, "deck1.fx.focus");
        assert_eq!(lock(&bench.state.perform).decks[0].fx_focus, None);
    }

    #[test]
    fn the_unit_plays_its_effects_on_the_master_or_on_the_decks_chosen_in_use() {
        use prisme_engine::{Command, UnitTo};
        let bench = Bench::new();
        press(&bench, "unit.fx2.reverb");
        set(&bench, "unit.fx2.mix", 0.8);
        let steps = Input::Steps { steps: 2.0, step: None };
        bench.perform("unit.fx2.beats", steps, Source::Interface { confirmed: false }).unwrap();
        let slot = lock(&bench.state.unit).slots[1];
        assert_eq!((slot.kind, slot.enabled, slot.mix, slot.beats), (Effect::Reverb, true, 0.8, 4.0));
        assert_eq!(lock(&bench.state.decks)[1].fx.slots[1], Default::default(), "no deck's");

        bench.sent();
        press(&bench, "unit.deck2");
        press(&bench, "unit.deck3");
        let sent = bench.sent();
        let to = UnitTo { master: false, decks: [false, true, false, false] };
        assert!(matches!(sent[..], [Command::SetUnitTo { to: t }] if t == to), "a deck not in use");
        press(&bench, "unit.master.on");
        let unit = || *lock(&bench.state.unit);
        assert_eq!((unit().master, unit().decks), (true, [false; 4]), "the master instead");
        press(&bench, "unit.deck1");
        assert_eq!((unit().master, unit().decks), (false, [true, false, false, false]), "a deck instead");
    }

    #[test]
    fn the_chain_goes_from_part_to_part_of_the_track_as_it_is_separated() {
        let bench = Bench::new();
        let part = |bench: &Bench| lock(&bench.state.decks)[0].fx.part;
        press(&bench, "deck1.fx.part");
        assert_eq!(part(&bench), None, "no track: the whole deck");
        bench.load(0, 1.0, None);
        lock(&bench.state.tracks)[0].as_mut().unwrap().stems[prisme_engine::Stem::Vocals as usize] =
            Some(std::sync::Arc::new(prisme_media::TrackAudio::from_interleaved(48_000, vec![0.0; 2])));
        press(&bench, "deck1.fx.part");
        assert_eq!(part(&bench), Some(prisme_control::StemPart::Vocals));
        press(&bench, "deck1.fx.part");
        assert_eq!(part(&bench), Some(prisme_control::StemPart::Instrumental));
        press(&bench, "deck1.fx.part");
        assert_eq!(part(&bench), None);
    }
}

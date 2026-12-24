//! The chains of beat effects, a deck's and the unit's of the software mixer: each slot's
//! effect and settings, the chain on or off; a deck's on the part of its track chosen, the slot
//! its three knobs are focused on and the one the screen shows; what the unit is played on.

use super::Performing;
use crate::dto::{FxChainName, FxDto, SavedFxChain, SeparationDto};
use crate::error::{AppError, AppResult};
use crate::state::{fx_commands, lock, AppState};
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

///
/// The unit turned on while it plays nowhere goes on the master: a controller may not have told yet
/// where its switch puts it.
pub fn set_fx_enabled(state: &AppState, chain: Chain, slot: usize, enabled: bool) -> AppResult<()> {
    let nowhere = lock(&state.unit).is_nowhere();
    if enabled && chain == Chain::Unit && nowhere {
        set_unit_on(state, UnitOn::Master, true)?;
    }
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

/// The part of the track slot `slot` of the chain of `deck` is on, where separated (`None`: the
/// whole deck).
pub fn set_fx_part(state: &AppState, deck: usize, slot: usize, part: Option<StemPart>) -> AppResult<()> {
    check_fx_slot(slot)?;
    let command = Command::SetFxParts { deck, slot, parts: effect_parts(part) };
    state.set_deck(deck, |d| d.fx.parts[slot] = part, command)
}

/// Slot `slot` of the chain of `deck` on the next part of its track it can be on (as the track
/// is separated), after the last on the whole deck again.
pub fn next_fx_part(state: &AppState, deck: usize, slot: usize) -> AppResult<()> {
    check_fx_slot(slot)?;
    let separation = state.with_track(deck, |t| t.separation()).unwrap_or(SeparationDto::None);
    let parts = separation.parts();
    let next = match lock(&state.decks)[deck].fx.parts[slot] {
        None => parts.first(),
        Some(part) => parts.iter().position(|&p| p == part).and_then(|at| parts.get(at + 1)),
    };
    set_fx_part(state, deck, slot, next.copied())
}

/// The effect `step` places after the slot's (before it, negative), on or off as it was.
pub(super) fn cycle_fx(state: &AppState, chain: Chain, slot: usize, step: isize) -> AppResult<()> {
    let effect = self::slot(state, chain, slot).kind;
    let at = Effect::NAMED.iter().position(|e| *e == effect).unwrap_or(0) as isize;
    let next = Effect::NAMED[(at + step).rem_euclid(Effect::NAMED.len() as isize) as usize];
    set_fx(state, chain, slot, next)
}

/// The effects of `chain` kept as `name`, over the chain of that name if one is; returns its id.
pub fn save_fx_chain(state: &AppState, chain: Chain, name: &str) -> AppResult<u32> {
    let name = name.trim();
    if name.is_empty() {
        return Err(AppError::EmptyFxChainName);
    }
    let slots = slots(state, chain)?;
    let mut id = 0;
    state.update_preferences(|p| {
        let chains = &mut p.fx_chains;
        id = match chains.iter_mut().find(|c| c.name == name) {
            Some(kept) => {
                kept.slots = slots;
                kept.id
            }
            None => {
                let id = chains.iter().map(|c| c.id + 1).max().unwrap_or(1);
                chains.push(SavedFxChain { id, name: name.to_owned(), slots });
                id
            }
        };
    });
    set_saved(state, chain, id);
    Ok(id)
}

/// The saved chain `id` put on `chain`: each slot's effect, on or off, its knobs and its period.
pub fn load_fx_chain(state: &AppState, chain: Chain, id: u32) -> AppResult<()> {
    let saved = state.preferences.read(|p| p.fx_chains.iter().find(|c| c.id == id).map(|c| c.slots));
    let saved = saved.ok_or(AppError::NoSavedFxChain { id })?;
    let enabled = match chain {
        Chain::Deck(deck) => {
            AppState::deck_exists(deck)?;
            state.decks.change(|d| {
                d[deck].fx.slots = saved;
                d[deck].fx.enabled
            })
        }
        Chain::Unit => state.unit.change(|u| {
            u.slots = saved;
            u.enabled
        }),
    };
    set_saved(state, chain, id);
    fx_commands(chain, &saved, enabled).into_iter().try_for_each(|c| state.send_if_running(c))
}

/// The saved chain after the one `chain` holds (`step` -1: before it), round the list; with
/// none held, the first (the last).
pub fn step_fx_chain(state: &AppState, chain: Chain, step: isize) -> AppResult<()> {
    let ids: Vec<u32> = state.preferences.read(|p| p.fx_chains.iter().map(|c| c.id).collect());
    let held = match chain {
        Chain::Deck(deck) => {
            AppState::deck_exists(deck)?;
            lock(&state.decks)[deck].fx.saved
        }
        Chain::Unit => lock(&state.unit).saved,
    };
    let count = ids.len() as isize;
    let next = match held.and_then(|id| ids.iter().position(|&i| i == id)) {
        _ if count == 0 => return Ok(()),
        Some(at) => (at as isize + step).rem_euclid(count),
        None if step > 0 => 0,
        None => count - 1,
    };
    load_fx_chain(state, chain, ids[next as usize])
}

/// The saved chains, by the names they are chosen by.
pub fn saved_chains(state: &AppState) -> Vec<FxChainName> {
    state
        .preferences
        .read(|p| p.fx_chains.iter().map(|c| FxChainName { id: c.id, name: c.name.clone() }).collect())
}

/// The saved chain `id` forgotten.
pub fn delete_fx_chain(state: &AppState, id: u32) -> AppResult<()> {
    state.update_preferences(|p| p.fx_chains.retain(|c| c.id != id));
    Ok(())
}

/// The slots of `chain` as the backend keeps them.
fn slots(state: &AppState, chain: Chain) -> AppResult<[FxDto; FX_SLOTS]> {
    Ok(match chain {
        Chain::Deck(deck) => {
            AppState::deck_exists(deck)?;
            lock(&state.decks)[deck].fx.slots
        }
        Chain::Unit => lock(&state.unit).slots,
    })
}

fn set_saved(state: &AppState, chain: Chain, id: u32) {
    match chain {
        Chain::Deck(deck) => state.decks.change(|d| d[deck].fx.saved = Some(id)),
        Chain::Unit => state.unit.change(|u| u.saved = Some(id)),
    }
}

impl Performing<'_> {
    /// `effect` put in the slot and on while its key is `held`. Of the keys held, the last
    /// pressed plays, and the one before once it is let go; with none held the slot is off.
    pub(super) fn hold_fx(&self, chain: Chain, slot: usize, effect: Effect, held: bool) -> AppResult<()> {
        check_fx_slot(slot)?;
        let row = match chain {
            Chain::Deck(deck) => deck,
            Chain::Unit => MAX_DECKS,
        };
        let (before, now) = self.memory().fx_held[row][slot].press(effect.index(), held);
        if before == now {
            return Ok(());
        }
        let Some(now) = now else { return set_fx_enabled(self.state, chain, slot, false) };
        let effect = Effect::NAMED[now];
        if self::slot(self.state, chain, slot).kind != effect {
            set_fx(self.state, chain, slot, effect)?;
        }
        set_fx_enabled(self.state, chain, slot, true)
    }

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

    /// The slot of the chain of `deck` the screen shows on the next part of its track.
    pub(super) fn next_fx_part(&self, deck: usize) -> AppResult<()> {
        let slot = self.perform_state().decks[deck].fx_shown;
        next_fx_part(self.state, deck, slot)
    }
}

/// The slot of the chain of `deck` the screen's knobs act on.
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

    fn hold(bench: &Bench, id: &str, held: bool) {
        bench.press(id, if held { 1.0 } else { 0.0 }).unwrap();
    }

    #[test]
    fn an_effect_key_plays_its_effect_while_held_and_the_next_keys_go_round() {
        let bench = Bench::new();
        let slot = || lock(&bench.state.decks)[1].fx.slots[2];
        hold(&bench, "deck2.fx3.reverb", true);
        set(&bench, "deck2.fx3.param2", 0.9);
        assert_eq!((slot().kind, slot().enabled), (Effect::Reverb, true));
        hold(&bench, "deck2.fx3.reverb", false);
        assert_eq!((slot().kind, slot().enabled, slot().param2), (Effect::Reverb, false, 0.9), "let go: off");
        hold(&bench, "deck2.fx3.reverb", false);
        assert!(!slot().enabled, "a release unheard of");
        press(&bench, "deck2.fx3.previous");
        press(&bench, "deck2.fx3.previous");
        press(&bench, "deck2.fx3.previous");
        assert_eq!(slot().kind, Effect::Bitcrusher, "round past the first");
        assert!(!slot().enabled, "on or off as it was");
        press(&bench, "deck2.fx3.next");
        assert_eq!(slot().kind, Effect::Echo);
    }

    #[test]
    fn of_the_effect_keys_held_the_last_pressed_plays_and_the_one_before_once_it_is_let_go() {
        let bench = Bench::new();
        let slot = || lock(&bench.state.decks)[0].fx.slots[0];
        let playing = || (slot().kind, slot().enabled);
        let lit = || prisme_actions::pads::Pads::of(&bench.view(), 0).fx.lit;
        assert_eq!(lit(), 0);
        hold(&bench, "deck1.fx.echo", true);
        hold(&bench, "deck1.fx.reverb", true);
        assert_eq!(playing(), (Effect::Reverb, true));
        assert_eq!(lit(), 1 << Effect::Reverb.index(), "lit while held");
        hold(&bench, "deck1.fx.echo", false);
        assert_eq!(playing(), (Effect::Reverb, true), "another still held");
        hold(&bench, "deck1.fx.gate", true);
        hold(&bench, "deck1.fx.gate", false);
        assert_eq!(playing(), (Effect::Reverb, true), "back to the one held before");
        hold(&bench, "deck1.fx.reverb", false);
        assert_eq!(playing(), (Effect::Reverb, false));
        assert_eq!(lit(), 0);
        hold(&bench, "deck1.fx2.echo", true);
        assert!(lock(&bench.state.decks)[0].fx.slots[1].enabled, "each slot has its own");
        assert!(!slot().enabled);
    }

    #[test]
    fn the_unit_plays_an_effect_while_its_key_is_held() {
        let bench = Bench::new();
        let slot = || lock(&bench.state.unit).slots[1];
        hold(&bench, "unit.fx2.flanger", true);
        assert_eq!((slot().kind, slot().enabled), (Effect::Flanger, true));
        assert!(!lock(&bench.state.decks)[0].fx.slots[1].enabled, "no deck's");
        hold(&bench, "unit.fx2.flanger", false);
        assert!(!slot().enabled);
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
        hold(&bench, "unit.fx2.reverb", true);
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
    fn a_chain_saved_comes_back_on_any_chain_and_the_keys_go_through_them() {
        use crate::error::AppError;
        use prisme_engine::{Chain, Command};
        let bench = Bench::new();
        let deck = |d: usize| lock(&bench.state.decks)[d].fx;
        assert!(matches!(
            super::save_fx_chain(&bench.state, Chain::Deck(0), " "),
            Err(AppError::EmptyFxChainName)
        ));
        hold(&bench, "deck1.fx2.reverb", true);
        set(&bench, "deck1.fx2.mix", 0.8);
        let build = super::save_fx_chain(&bench.state, Chain::Deck(0), " Build ").unwrap();
        hold(&bench, "deck1.fx3.gate", true);
        let gate = super::save_fx_chain(&bench.state, Chain::Deck(0), "Gate").unwrap();
        assert_eq!(super::save_fx_chain(&bench.state, Chain::Deck(0), "Build").unwrap(), build, "over it");
        let names = || super::saved_chains(&bench.state).into_iter().map(|c| c.name).collect::<Vec<_>>();
        assert_eq!(names(), ["Build", "Gate"]);
        assert_eq!(super::saved_chains(&bench.state).iter().map(|c| c.id).collect::<Vec<_>>(), [build, gate]);

        super::load_fx_chain(&bench.state, Chain::Deck(1), gate).unwrap();
        assert_eq!((deck(1).slots, deck(1).saved), (deck(0).slots, Some(gate)));
        let mix = |c: &Command| matches!(c, Command::SetFxMix { chain: Chain::Deck(1), slot: 1, mix } if *mix == 0.8);
        assert!(bench.sent().iter().any(mix), "to the engine");
        press(&bench, "deck2.fx.saved.next");
        assert_eq!(deck(1).saved, Some(build), "round the list");
        press(&bench, "unit.fx.saved.previous");
        assert_eq!(lock(&bench.state.unit).saved, Some(gate), "none held: the last");
        assert_eq!(lock(&bench.state.unit).slots[2].kind, Effect::Gate);

        super::delete_fx_chain(&bench.state, gate).unwrap();
        assert_eq!(names(), ["Build"]);
        assert!(matches!(
            super::load_fx_chain(&bench.state, Chain::Deck(0), gate),
            Err(AppError::NoSavedFxChain { .. })
        ));
    }

    #[test]
    fn the_slot_shown_goes_from_part_to_part_of_the_track_as_it_is_separated() {
        use prisme_control::StemPart::{Instrumental, Vocals};
        use prisme_engine::{Command, FX_SLOTS};
        let bench = Bench::new();
        let parts = |bench: &Bench| lock(&bench.state.decks)[0].fx.parts;
        press(&bench, "deck1.fx.part");
        assert_eq!(parts(&bench), [None; FX_SLOTS], "no track: the whole deck");
        bench.load(0, 1.0, None);
        lock(&bench.state.tracks)[0].as_mut().unwrap().stems[prisme_engine::Stem::Vocals as usize] =
            Some(std::sync::Arc::new(prisme_media::TrackAudio::from_interleaved(48_000, vec![0.0; 2])));
        press(&bench, "deck1.fx.part");
        assert_eq!(parts(&bench), [Some(Vocals), None, None]);
        super::show_fx_slot(&bench.state, 0, 2).unwrap();
        bench.sent();
        press(&bench, "deck1.fx.part");
        press(&bench, "deck1.fx.part");
        assert_eq!(parts(&bench), [Some(Vocals), None, Some(Instrumental)], "each slot on its own part");
        let sent = bench.sent();
        assert!(matches!(sent.last(), Some(Command::SetFxParts { deck: 0, slot: 2, .. })), "to the engine");
        press(&bench, "deck1.fx.part");
        assert_eq!(parts(&bench), [Some(Vocals), None, None]);
    }
}

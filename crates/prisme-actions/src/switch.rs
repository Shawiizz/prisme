//! The switches the actions turn (a deck's sync or key lock, an effect slot, the talkover, the
//! quantize…): which one a target turns and how, and whether it is on, read once for its key's
//! light and for what its key turns it to.

use crate::view::{LoopEdge, Sees};
use prisme_control::{
    DeckAction, DeckSwitch, FxAction, GeneralAction, MixerAction, MixerSwitch, Target, Turn, UnitAction,
    UnitOn,
};
use serde::{Deserialize, Serialize};

/// A switch the actions turn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Switch {
    Deck(usize, DeckSwitch),
    /// A slot of a deck's effect chain: deck, slot.
    Fx(usize, usize),
    /// A slot of the unit of effects.
    UnitFx(usize),
    /// The whole chain of the unit of effects.
    UnitChain,
    /// The unit of effects played on the master or on a deck.
    UnitOn(UnitOn),
    Mixer(MixerSwitch),
    /// A live source heard in the master.
    LiveOn(LiveSource),
    /// A live source heard in the headphones.
    LiveCue(LiveSource),
    Quantize,
}

/// A live source of the software mixer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum LiveSource {
    Mic,
    Aux,
}

impl LiveSource {
    pub const ALL: [LiveSource; 2] = [LiveSource::Mic, LiveSource::Aux];

    /// The source beside it.
    pub fn other(self) -> Self {
        match self {
            LiveSource::Mic => LiveSource::Aux,
            LiveSource::Aux => LiveSource::Mic,
        }
    }
}

impl Switch {
    /// The switch `target` turns, and how (the live sources' keys turn theirs over: they have
    /// no `.on` nor `.off`); none for a target that turns no switch.
    pub fn of(target: &Target) -> Option<(Switch, Turn)> {
        Some(match *target {
            Target::Deck(deck, DeckAction::Switch(switch, turn)) => (Switch::Deck(deck, switch), turn),
            Target::Deck(deck, DeckAction::Fx(slot, FxAction::Enabled(turn))) => {
                (Switch::Fx(deck, slot), turn)
            }
            Target::Unit(UnitAction::Fx(slot, FxAction::Enabled(turn))) => (Switch::UnitFx(slot), turn),
            Target::Unit(UnitAction::Chain(turn)) => (Switch::UnitChain, turn),
            Target::Unit(UnitAction::On(on, turn)) => (Switch::UnitOn(on), turn),
            Target::Mixer(MixerAction::Switch(switch, turn)) => (Switch::Mixer(switch), turn),
            Target::Mixer(MixerAction::MicOn) => (Switch::LiveOn(LiveSource::Mic), Turn::Over),
            Target::Mixer(MixerAction::AuxOn) => (Switch::LiveOn(LiveSource::Aux), Turn::Over),
            Target::Mixer(MixerAction::MicCue) => (Switch::LiveCue(LiveSource::Mic), Turn::Over),
            Target::Mixer(MixerAction::AuxCue) => (Switch::LiveCue(LiveSource::Aux), Turn::Over),
            Target::General(GeneralAction::Quantize(turn)) => (Switch::Quantize, turn),
            _ => return None,
        })
    }

    /// Whether it is on, as `sees` sees the application.
    pub fn is_on(self, sees: &impl Sees) -> bool {
        let live = |live: LiveSource| {
            let mixer = sees.mixer();
            match live {
                LiveSource::Mic => mixer.mic,
                LiveSource::Aux => mixer.aux,
            }
        };
        let adjusts = |deck: usize, edge| {
            sees.status(deck).looping.active && sees.deck(deck).loop_adjusted == Some(edge)
        };
        match self {
            Switch::Deck(deck, switch) => match switch {
                DeckSwitch::Sync => sees.status(deck).sync.locked,
                DeckSwitch::Slip => sees.status(deck).slip_mode,
                DeckSwitch::Reverse => sees.status(deck).reverse,
                DeckSwitch::Repeat => sees.deck(deck).repeat,
                DeckSwitch::FaderStart => sees.deck(deck).fader_start,
                DeckSwitch::KeyLock => sees.deck(deck).key_lock,
                DeckSwitch::Headphones => sees.deck(deck).cue,
                DeckSwitch::Mute => sees.deck(deck).mute,
                DeckSwitch::Passthrough => sees.deck(deck).passthrough,
                DeckSwitch::Vinyl => sees.deck(deck).vinyl,
                DeckSwitch::JogScratch => sees.deck(deck).jog_scratch,
                DeckSwitch::LoopInAdjust => adjusts(deck, LoopEdge::In),
                DeckSwitch::LoopOutAdjust => adjusts(deck, LoopEdge::Out),
                DeckSwitch::FxChain => sees.deck(deck).fx.enabled,
            },
            Switch::Fx(deck, slot) => sees.deck(deck).fx.slots[slot].enabled,
            Switch::UnitFx(slot) => sees.mixer().unit.fx.slots[slot].enabled,
            Switch::UnitChain => sees.mixer().unit.fx.enabled,
            Switch::UnitOn(on) => sees.mixer().unit.is_on(on),
            Switch::Mixer(switch) => {
                let mixer = sees.mixer();
                match switch {
                    MixerSwitch::HeadphonesSplit => mixer.split_cue,
                    MixerSwitch::Talkover => mixer.talkover,
                    MixerSwitch::CrossfaderReverse => mixer.crossfader_reverse,
                }
            }
            Switch::LiveOn(source) => live(source).on,
            Switch::LiveCue(source) => live(source).cue,
            Switch::Quantize => sees.quantize(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view::fixtures::view;

    /// What the key of `id` turns its switch to, as `view` shows the application.
    fn turned(id: &str, view: &crate::view::View) -> Option<bool> {
        let (switch, turn) = Switch::of(&id.parse().unwrap())?;
        Some(turn.turns(switch.is_on(view)))
    }

    #[test]
    fn a_switch_turned_over_flips_and_one_turned_on_or_off_stays_so() {
        let mut v = view();
        v.decks[1].key_lock = true;
        assert_eq!(turned("deck2.keylock", &v), Some(false));
        assert_eq!(turned("deck2.keylock.on", &v), Some(true));
        assert_eq!(turned("deck1.keylock.off", &v), Some(false));
        v.mixer.mic.on = true;
        assert_eq!(turned("mixer.mic.on", &v), Some(false), "a toggle");
        assert_eq!(turned("general.quantize.on", &v), Some(true));
        v.status.decks[0].sync.locked = true;
        assert_eq!(turned("deck1.sync.on", &v), Some(true), "the engine's own");
        assert_eq!(turned("deck1.play", &v), None);
    }

    #[test]
    fn the_jog_moves_an_end_of_the_loop_only_while_it_plays() {
        let mut v = view();
        v.decks[0].loop_adjusted = Some(LoopEdge::Out);
        assert_eq!(turned("deck1.loop.out.adjust", &v), Some(true), "no loop plays");
        v.status.decks[0].looping.active = true;
        assert_eq!(turned("deck1.loop.out.adjust", &v), Some(false));
        assert_eq!(turned("deck1.loop.in.adjust", &v), Some(true), "the other end");
    }
}

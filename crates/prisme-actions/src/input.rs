//! How a control's moves reach its action: a fader picks its setting up before moving it, an
//! encoder's steps below one add up, an encoder on a fader's action moves it from where it
//! stands. Two controllers on one action each pick it up on their own.

use crate::knobs::home;
use crate::switch::Switch;
use crate::view::band_index;
use prisme_control::{
    DeckAction, FxAction, Kind, MixerAction, Pickup, StepCarry, Target, Turn, UnitAction, FX_SLOTS, MAX_DECKS,
};
use std::collections::HashMap;

/// How far a step of an encoder moves a fader's action when its profile does not say.
const ENCODER_STEP: f32 = 1.0 / 64.0;
/// A knob this close to where it rests is there.
const AT_HOME: f32 = 1e-5;

/// What a control gives its action.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Input {
    /// A key's value (down above 0, however softly) or a fader's position, 0 to 1.
    Value(f32),
    /// An encoder's steps, each moving a fader's action by `step` of its travel.
    Steps { steps: f32, step: Option<f32> },
    /// A position a key puts a fader's action at, whatever it stands at: no pickup.
    Set(f32),
    /// Where a control that stays stands (see [`stays`]), not moved: its action goes there unless
    /// it is heard.
    Stands(f32),
}

impl Input {
    /// `value`, or so many `steps` if it is an encoder's.
    pub fn of(value: f32, steps: bool, step: Option<f32>) -> Self {
        if steps {
            Input::Steps { steps: value, step }
        } else {
            Input::Value(value)
        }
    }

    /// How much it moves: a value, or steps.
    pub fn amount(self) -> f32 {
        match self {
            Input::Value(value) | Input::Set(value) | Input::Stands(value) => value,
            Input::Steps { steps, .. } => steps,
        }
    }
}

/// Where an encoder turned by `travel` takes a knob from `at`: within its travel, and stopped at
/// `home` on its way past it, as by the notch of a knob that has one.
fn turned(at: f32, travel: f32, home: Option<f32>) -> f32 {
    let to = (at + travel).clamp(0.0, 1.0);
    let Some(home) = home else { return to };
    let (before, after) = (at - home, to - home);
    let passes = before.abs() > AT_HOME && before * after < 0.0;
    if passes || after.abs() <= AT_HOME {
        home
    } else {
        to
    }
}

/// Whether a control driving `target` by its place is one that stays there, its setting with it: a
/// fader, a knob, a switch of a few positions; not a strip that seeks, nor a switch turning a
/// setting over.
pub fn stays(target: &Target) -> bool {
    match *target {
        Target::Deck(_, DeckAction::Position) => false,
        Target::Deck(_, DeckAction::CrossfaderSide(_) | DeckAction::Fx(_, FxAction::Effect(_)))
        | Target::Unit(UnitAction::Fx(_, FxAction::Effect(_)))
        | Target::Mixer(MixerAction::CrossfaderCurveSmooth | MixerAction::CrossfaderCurveSharp) => true,
        Target::Deck(..) | Target::Unit(_) | Target::Mixer(_) => {
            target.kind() == Kind::Fader || Switch::of(target).is_some_and(|(_, turn)| turn != Turn::Over)
        }
        _ => false,
    }
}

/// What an action is given once its control is read.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Given {
    /// A key's value, or a fader's new position.
    Value(f32),
    /// Whole steps of an encoder.
    Steps(i32),
}

impl Given {
    /// A key's: down, however softly a pad was hit.
    pub fn pressed(self) -> bool {
        matches!(self, Given::Value(value) if value > 0.0)
    }
}

/// What is kept of a controller's control of an action between its moves.
#[derive(Debug, Default)]
struct ControlMemory {
    pickup: Pickup,
    /// What is left of the steps short of a whole one.
    steps: StepCarry,
}

/// The controls of the controllers, by controller and action.
#[derive(Debug, Default)]
pub struct Inputs {
    devices: HashMap<String, HashMap<Target, ControlMemory>>,
}

impl Inputs {
    /// What `input` of a control of `device` gives `target`, whose setting stands at
    /// `position` if it is a fader's (0 to 1) and is `heard` or not; `None` while it gives
    /// nothing: a fader that has not picked its setting up, steps short of a whole one, an
    /// encoder on a key.
    pub fn resolve(
        &mut self,
        device: &str,
        target: &Target,
        input: Input,
        position: Option<f32>,
        heard: bool,
    ) -> Option<Given> {
        match input {
            Input::Steps { steps, step } if target.kind() != Kind::Encoder => position
                .map(|at| Given::Value(turned(at, steps * step.unwrap_or(ENCODER_STEP), home(target)))),
            Input::Steps { steps, .. } => {
                let whole = self.memory(device, target).steps.whole(steps);
                (whole != 0).then_some(Given::Steps(whole))
            }
            Input::Value(value) => match position {
                Some(at) => {
                    let takes = self.memory(device, target).pickup.takes(value, at, heard);
                    takes.then_some(Given::Value(value))
                }
                None => {
                    if stays(target) {
                        self.put(device, target, value);
                    }
                    Some(Given::Value(value))
                }
            },
            Input::Set(value) => Some(Given::Value(value)),
            Input::Stands(value) if heard => {
                self.memory(device, target).pickup.lose(value);
                None
            }
            Input::Stands(value) => {
                self.memory(device, target).pickup.put(value);
                Some(Given::Value(value))
            }
        }
    }

    /// Whether the action of `target` has yet to go where the control of `device` driving it
    /// stands: not told yet, or not able to go there then (see [`Pickup`]).
    pub fn waits(&self, device: &str, target: &Target) -> bool {
        let memory = self.devices.get(device).and_then(|targets| targets.get(target));
        memory.is_none_or(|memory| memory.pickup.waits())
    }

    /// Whether the control of `device` driving `target`, standing at `place`, has yet to be brought
    /// to its setting, now at `position`, to drive it (see [`Pickup::apart`]).
    pub fn apart(&self, device: &str, target: &Target, place: f32, position: f32) -> bool {
        let memory = self.devices.get(device).and_then(|targets| targets.get(target));
        memory.map_or_else(|| Pickup::default().apart(place, position), |m| m.pickup.apart(place, position))
    }

    /// The action of `target` is being put at `value`, where the control of `device` stands: it
    /// no longer waits to be.
    pub fn put(&mut self, device: &str, target: &Target, value: f32) {
        self.memory(device, target).pickup.put(value);
    }

    /// How far `input` of a control of `device` moves the fader of `target`, a share of its
    /// travel, from wherever its setting stands: for a setting several faders move together, none
    /// standing where the others took it. None for a position it is put at, and for the first move
    /// of a fader.
    pub fn travel(&mut self, device: &str, target: &Target, input: Input) -> Option<f32> {
        match input {
            Input::Value(value) | Input::Stands(value) => self.memory(device, target).pickup.travelled(value),
            Input::Steps { steps, step } => Some(steps * step.unwrap_or(ENCODER_STEP)),
            Input::Set(_) => None,
        }
    }

    /// `input` of a control of `device` given nothing, `target` unable to do anything: a fader
    /// moved meanwhile picks its setting up again before it drives it, and what waits to go where
    /// its control stands still does. An encoder's steps short of a whole one stay as they were.
    pub fn lose(&mut self, device: &str, target: &Target, input: Input) {
        if let (Input::Value(value) | Input::Stands(value), true) = (input, stays(target)) {
            self.memory(device, target).pickup.lose(value);
        }
    }

    /// `device` was opened: its controls may have moved meanwhile, and tell again where they stand.
    pub fn forget(&mut self, device: &str) {
        self.devices.remove(device);
    }

    /// The name of `device` is copied once, on its first move, not on each.
    fn memory(&mut self, device: &str, target: &Target) -> &mut ControlMemory {
        if !self.devices.contains_key(device) {
            self.devices.insert(device.to_owned(), HashMap::new());
        }
        let held = self.devices.get_mut(device).expect("inserted above");
        held.entry(target.clone()).or_default()
    }
}

/// A fader over a few steps (the effects, the periods), each an equal part of its travel. Its
/// position is the one it was last given while that still gives the step in use: a
/// controller's fader moving within a step keeps it.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Stepped {
    given: Option<f32>,
}

impl Stepped {
    /// The step of `count` at `position`.
    fn step_at(position: f32, count: usize) -> usize {
        ((position * count as f32).floor().max(0.0) as usize).min(count - 1)
    }

    /// Given `position`: the step of `count` it gives.
    pub fn give(&mut self, position: f32, count: usize) -> usize {
        self.given = Some(position);
        Self::step_at(position, count)
    }

    /// Where it stands with step `step` of `count` in use.
    pub fn position(&self, step: usize, count: usize) -> f32 {
        match self.given {
            Some(given) if Self::step_at(given, count) == step => given,
            _ => Self::centre(step, count),
        }
    }

    /// The middle of step `step` of `count`.
    pub fn centre(step: usize, count: usize) -> f32 {
        (step as f32 + 0.5) / count as f32
    }
}

/// A fader silent over the start of its travel (an EQ band, a live input), where its setting
/// reads as full left: its position is the one it was last given while the setting is still
/// the one that gave, so that a controller's fader moving there keeps it.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct SilentEnd {
    /// The position given, and the setting's position it gave.
    given: Option<(f32, f32)>,
}

impl SilentEnd {
    /// Given `position`, the setting then reading as `setting`.
    pub fn give(&mut self, position: f32, setting: f32) {
        self.given = Some((position, setting));
    }

    /// Where it stands, its setting reading as `setting`.
    pub fn position(&self, setting: f32) -> f32 {
        match self.given {
            Some((given, gave)) if gave == setting => given,
            _ => setting,
        }
    }
}

/// Where the faders over a few steps or silent at an end were last given, by action, whoever
/// moved them (see [`Stepped`], [`SilentEnd`]): every deck's EQ bands, effect periods and
/// effects and key, the live sources' levels, the crossfader's curve.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Faders {
    silent_ends: [SilentEnd; SILENT_ENDS],
    stepped: [Stepped; STEPPED],
}

impl Default for Faders {
    fn default() -> Self {
        Self { silent_ends: [SilentEnd::default(); SILENT_ENDS], stepped: [Stepped::default(); STEPPED] }
    }
}

/// The EQ bands of every deck, then the microphone's and the aux line's levels.
const SILENT_ENDS: usize = MAX_DECKS * 3 + 2;
/// The period then the effect of every deck's slots, every deck's key, the period then the
/// effect of the unit's slots, then the crossfader's curve.
const STEPPED: usize = MAX_DECKS * FX_SLOTS * 2 + MAX_DECKS + FX_SLOTS * 2 + 1;
/// The keys a deck's key fader goes over: 12 semitones down to 12 up.
pub const KEY_STEPS: usize = 25;

impl Faders {
    /// The memory of `target`, if it is silent at an end.
    pub fn silent_end(&self, target: &Target) -> SilentEnd {
        silent_end(target).map_or(SilentEnd::default(), |i| self.silent_ends[i])
    }

    /// The memory of `target`, if it is over steps.
    pub fn stepped(&self, target: &Target) -> Stepped {
        stepped(target).map_or(Stepped::default(), |i| self.stepped[i])
    }

    /// `target`, silent at an end, given `position`, its setting then reading as `setting`.
    pub fn give_silent_end(&mut self, target: &Target, position: f32, setting: f32) {
        if let Some(i) = silent_end(target) {
            self.silent_ends[i].give(position, setting);
        }
    }

    /// `target`, over `count` steps, given `position`: the step it gives.
    pub fn give_stepped(&mut self, target: &Target, position: f32, count: usize) -> usize {
        match stepped(target) {
            Some(i) => self.stepped[i].give(position, count),
            None => Stepped::step_at(position, count),
        }
    }
}

fn silent_end(target: &Target) -> Option<usize> {
    match *target {
        Target::Deck(deck, DeckAction::Eq(band)) => Some(deck * 3 + band_index(band)),
        Target::Mixer(MixerAction::Mic) => Some(SILENT_ENDS - 2),
        Target::Mixer(MixerAction::Aux) => Some(SILENT_ENDS - 1),
        _ => None,
    }
}

fn stepped(target: &Target) -> Option<usize> {
    match *target {
        Target::Deck(deck, DeckAction::Fx(slot, FxAction::Period)) => Some((deck * FX_SLOTS + slot) * 2),
        Target::Deck(deck, DeckAction::Fx(slot, FxAction::Kind)) => Some((deck * FX_SLOTS + slot) * 2 + 1),
        Target::Deck(deck, DeckAction::Key) => Some(MAX_DECKS * FX_SLOTS * 2 + deck),
        Target::Unit(UnitAction::Fx(slot, FxAction::Period)) => {
            Some(MAX_DECKS * (FX_SLOTS * 2 + 1) + slot * 2)
        }
        Target::Unit(UnitAction::Fx(slot, FxAction::Kind)) => {
            Some(MAX_DECKS * (FX_SLOTS * 2 + 1) + slot * 2 + 1)
        }
        Target::Mixer(MixerAction::CrossfaderCurve) => Some(STEPPED - 1),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scales::{eq_gain, eq_knob, live_gain, live_knob, EqCut};

    fn target(id: &str) -> Target {
        id.parse().unwrap()
    }

    /// A 7-bit knob from full left to `to`.
    fn knob(to: f32) -> Vec<f32> {
        (0..=(to * 127.0).round() as u32).map(|i| i as f32 / 127.0).collect()
    }

    #[test]
    fn a_fader_picks_its_setting_up_on_each_controller_apart() {
        let mut inputs = Inputs::default();
        let volume = target("deck1.volume");
        let mut move_to =
            |device, value, at| inputs.resolve(device, &volume, Input::Value(value), Some(at), true);
        assert_eq!(move_to("DDJ", 0.5, 0.5), Some(Given::Value(0.5)));
        assert_eq!(move_to("Xone", 0.1, 0.5), None, "the other controller's fader is elsewhere");
        assert_eq!(move_to("DDJ", 0.6, 0.5), Some(Given::Value(0.6)));
        assert_eq!(move_to("Xone", 0.7, 0.6), Some(Given::Value(0.7)), "crossed it");
    }

    #[test]
    fn a_controller_opened_again_tells_anew_where_its_faders_stand() {
        let mut inputs = Inputs::default();
        let trim = target("deck1.trim");
        let stands = |inputs: &mut Inputs, value, at| {
            inputs.resolve("DDJ", &trim, Input::Value(value), Some(at), false)
        };
        assert_eq!(stands(&mut inputs, 0.0, 0.5), Some(Given::Value(0.0)));
        assert_eq!(stands(&mut inputs, 0.0, 0.5), None, "moved on the screen since");
        inputs.forget("DDJ");
        assert_eq!(stands(&mut inputs, 0.1, 0.5), Some(Given::Value(0.1)));
    }

    #[test]
    fn an_action_that_could_not_go_where_its_control_stands_waits_to() {
        let mut inputs = Inputs::default();
        let trim = target("deck1.trim");
        assert!(inputs.waits("DDJ", &trim), "nothing told yet");
        assert_eq!(inputs.resolve("DDJ", &trim, Input::Value(0.0), Some(0.5), true), None, "heard");
        assert!(inputs.waits("DDJ", &trim));
        assert_eq!(inputs.resolve("DDJ", &trim, Input::Stands(0.0), Some(0.5), true), None);
        assert!(inputs.waits("DDJ", &trim));
        let put = inputs.resolve("DDJ", &trim, Input::Stands(0.0), Some(0.5), false);
        assert_eq!(put, Some(Given::Value(0.0)));
        assert!(!inputs.waits("DDJ", &trim) && inputs.waits("Xone", &trim));
        let side = target("unit.deck1.on");
        inputs.lose("DDJ", &side, Input::Value(1.0));
        assert!(inputs.waits("DDJ", &side), "it could not turn");
        inputs.resolve("DDJ", &side, Input::Value(1.0), None, false);
        assert!(!inputs.waits("DDJ", &side));
    }

    #[test]
    fn faders_knobs_and_switches_stay_where_they_are_put_strips_keys_and_encoders_do_not() {
        let staying = [
            "deck1.trim",
            "deck2.eq.low",
            "deck1.pitch",
            "deck1.volume",
            "deck1.filter",
            "deck1.fx.knob1",
            "deck1.vocals.level",
            "mixer.crossfader",
            "mixer.mic",
            "unit.fx.mix",
            "unit.deck1.on",
            "deck1.mute.off",
            "deck1.crossfader.left",
            "deck1.fx.flanger",
        ];
        let moving = [
            "deck1.position",
            "deck1.play",
            "deck1.mute",
            "deck1.hotcue1",
            "deck1.jog",
            "library.next",
            "library.preview.seek",
            "general.library",
        ];
        assert_eq!(staying.map(|id| (id, stays(&target(id)))), staying.map(|id| (id, true)));
        assert_eq!(moving.map(|id| (id, stays(&target(id)))), moving.map(|id| (id, false)));
    }

    #[test]
    fn a_key_puts_a_fader_where_it_says_whatever_it_stands_at() {
        let mut inputs = Inputs::default();
        let crossfader = target("mixer.crossfader");
        assert_eq!(
            inputs.resolve("DDJ", &crossfader, Input::Value(0.5), Some(0.0), true),
            None,
            "a fader picks up"
        );
        assert_eq!(
            inputs.resolve("DDJ", &crossfader, Input::Set(0.5), Some(0.0), true),
            Some(Given::Value(0.5))
        );
    }

    #[test]
    fn a_key_and_a_fader_with_no_setting_take_their_value_as_it_comes() {
        let mut inputs = Inputs::default();
        assert_eq!(
            inputs.resolve("DDJ", &target("deck1.play"), Input::Value(0.3), None, true),
            Some(Given::Value(0.3))
        );
        let crossfader = target("mixer.crossfader");
        assert_eq!(
            inputs.resolve("DDJ", &crossfader, Input::Value(0.9), None, true),
            Some(Given::Value(0.9))
        );
    }

    #[test]
    fn an_encoder_adds_up_its_steps_below_one() {
        let mut inputs = Inputs::default();
        let browse = target("library.browse");
        let mut turn = |steps| inputs.resolve("DDJ", &browse, Input::Steps { steps, step: None }, None, true);
        assert_eq!(turn(0.4), None);
        assert_eq!(turn(0.4), None);
        assert_eq!(turn(0.4), Some(Given::Steps(1)));
        assert_eq!(turn(-2.5), Some(Given::Steps(-2)));
        assert_eq!(turn(-0.8), Some(Given::Steps(-1)), "with what was left");
    }

    #[test]
    fn an_encoder_moves_a_fader_from_where_it_stands_and_does_nothing_to_a_key() {
        let mut inputs = Inputs::default();
        let mut turn =
            |id, steps, step, at| inputs.resolve("DDJ", &target(id), Input::Steps { steps, step }, at, true);
        assert_eq!(turn("deck1.trim", 2.0, None, Some(0.5)), Some(Given::Value(0.5 + 2.0 / 64.0)));
        assert_eq!(
            turn("deck1.trim", -3.0, Some(0.25), Some(0.5)),
            Some(Given::Value(0.0)),
            "within its travel"
        );
        assert_eq!(turn("deck1.play", 1.0, None, None), None);
    }

    #[test]
    fn an_encoder_stops_a_knob_at_its_centre_wherever_it_comes_from() {
        let mut inputs = Inputs::default();
        let mut turn = |id, at, steps: f32| {
            let input = Input::Steps { steps, step: Some(0.04) };
            match inputs.resolve("DDJ", &target(id), input, Some(at), true) {
                Some(Given::Value(to)) => to,
                given => panic!("{given:?}"),
            }
        };
        for id in ["deck1.filter", "deck1.trim", "deck1.eq.low", "mixer.balance"] {
            for way in [-1.0, 1.0] {
                // to its end and past it, then back
                let end = (0..14).fold(0.5, |at, _| turn(id, at, way));
                assert_eq!(end, 0.5 + 0.5 * way);
                let back: Vec<f32> = (0..14)
                    .scan(end, |at, _| {
                        *at = turn(id, *at, -way);
                        Some(*at)
                    })
                    .collect();
                assert_eq!(back[12], 0.5, "{id}: {back:?}");
                assert!((back[13] - (0.5 - 0.04 * way)).abs() < 1e-6, "{id} goes on: {back:?}");
            }
        }
        assert!((turn("deck1.volume", 0.52, -1.0) - 0.48).abs() < 1e-6, "a fader has no centre");
    }

    /// A controller's fader sending each of `values` in turn to the setting of `state`,
    /// standing at its `position`, given with `give`.
    fn turn<S>(state: &mut S, values: &[f32], position: impl Fn(&S) -> f32, give: impl Fn(&mut S, f32)) {
        let mut inputs = Inputs::default();
        let fader = target("deck1.eq.low");
        for &value in values {
            let at = Some(position(state));
            if let Some(Given::Value(v)) = inputs.resolve("DDJ", &fader, Input::Value(value), at, true) {
                give(state, v);
            }
        }
    }

    #[test]
    fn an_eq_band_and_a_live_input_come_back_from_their_silent_end() {
        type Scale = fn(f32) -> f32;
        let eq: (Scale, Scale) = (|knob| eq_gain(knob, EqCut::Whole), |gain| eq_knob(gain, EqCut::Whole));
        let scales: [(Scale, Scale, f32); 2] = [(eq.0, eq.1, 0.5), (live_gain, live_knob, 0.75)];
        for (gain_of, knob_of, to) in scales {
            let mut fader = (0.0, SilentEnd::default());
            let position = |(gain, memory): &(f32, SilentEnd)| memory.position(knob_of(*gain));
            let give = |(gain, memory): &mut (f32, SilentEnd), v| {
                *gain = gain_of(v);
                memory.give(v, knob_of(*gain));
            };
            turn(&mut fader, &knob(to), position, give);
            assert!((fader.0 - 1.0).abs() < 0.1, "{}", fader.0);
        }

        // set to silent elsewhere: an encoder brings it back from there
        let mut inputs = Inputs::default();
        let (mut gain, mut memory) = (0.0, SilentEnd::default());
        let band = target("deck1.eq.low");
        for _ in 0..4 {
            let position = Some(memory.position(eq.1(gain)));
            let step = Input::Steps { steps: 1.0, step: None };
            if let Some(Given::Value(v)) = inputs.resolve("DDJ", &band, step, position, true) {
                gain = eq.0(v);
                memory.give(v, eq.1(gain));
            }
        }
        assert!(gain > 0.0);
    }

    #[test]
    fn a_stepped_fader_keeps_a_controller_within_a_step() {
        // the periods of an effect, 1/8 to 8 beats: 7 steps
        let mut period = Stepped::default();
        assert!((period.position(3, 7) - 3.5 / 7.0).abs() < 1e-6);
        assert_eq!(period.give(1.0, 7), 6);
        assert_eq!(period.give(0.2, 7), 1);
        assert_eq!(period.position(1, 7), 0.2);
        // changed elsewhere, to 2 beats
        assert!((period.position(4, 7) - 4.5 / 7.0).abs() < 1e-6);
        // the 8 effects
        let mut kind = Stepped::default();
        assert_eq!(kind.give(0.99, 8), 7);
        assert_eq!(kind.give(0.4, 8), 3);
        assert_eq!(kind.position(3, 8), 0.4);
    }

    #[test]
    fn a_key_fader_and_an_encoder_reach_every_semitone() {
        let key = target("deck1.key");
        // a fader moved slowly up from the middle, its key read back as it stands
        let mut faders = Faders::default();
        let mut inputs = Inputs::default();
        let mut shift = 12;
        for value in (64..=127).map(|i| i as f32 / 127.0) {
            let at = Some(faders.stepped(&key).position(shift, KEY_STEPS));
            if let Some(Given::Value(v)) = inputs.resolve("DDJ", &key, Input::Value(value), at, true) {
                shift = faders.give_stepped(&key, v, KEY_STEPS);
            }
        }
        assert_eq!(shift, KEY_STEPS - 1, "12 semitones up");
        // an encoder, a step at a time from the middle
        let (mut faders, mut inputs, mut shift) = (Faders::default(), Inputs::default(), 12);
        let mut keys = Vec::new();
        for _ in 0..8 {
            let at = Some(faders.stepped(&key).position(shift, KEY_STEPS));
            let step = Input::Steps { steps: 1.0, step: None };
            if let Some(Given::Value(v)) = inputs.resolve("DDJ", &key, step, at, true) {
                shift = faders.give_stepped(&key, v, KEY_STEPS);
            }
            keys.push(shift);
        }
        assert!(keys.windows(2).all(|k| k[1] <= k[0] + 1), "a semitone at most a step: {keys:?}");
        assert!(shift >= 14, "{keys:?}");
    }

    #[test]
    fn the_crossfader_curve_switches_along_a_knob_both_ways() {
        let mut curve = (0, Stepped::default());
        let position = |(step, memory): &(usize, Stepped)| memory.position(*step, 2);
        let give = |(step, memory): &mut (usize, Stepped), v| *step = memory.give(v, 2);
        turn(&mut curve, &knob(1.0), position, give);
        assert_eq!(curve.0, 1);
        let back: Vec<f32> = knob(1.0).into_iter().rev().collect();
        turn(&mut curve, &back, position, give);
        assert_eq!(curve.0, 0);
    }
}

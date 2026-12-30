//! The controller profiles: what a controller has and what each control does, by name; how
//! the controller speaks is its driver's. A profile is read into the [`Model`] the
//! controllers run on, its sides and pad pages into modes.

use crate::driver::{self, Hardware};
use crate::hid::Field;
use crate::id::TargetId;
use crate::light::{LightValues, OFF, ON};
use crate::mapping::{Chord, Encoding, FaderSet, Hold, ProfileControl, Shift, When};
use crate::message::Control;
use crate::model::{Meter, MeterLed, MeterOn, ModeGroup, Model, Output, ProfileLight, JOG_STEPS_PER_TURN};
use crate::target::Target;
use indexmap::IndexMap;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::sync::OnceLock;

/// How long a key is held before its `hold` action, when the profile does not tell.
pub const HOLD_MS: u32 = 500;
/// How soon a second press is a double one, when the profile does not tell.
pub const DOUBLE_MS: u32 = 300;

/// The first parts of the actions that are no deck's: a deck's control naming one drives it
/// as it is.
const NO_DECKS: [&str; 7] = ["general", "mixer", "library", "autodj", "sampler", "main", "mode"];

/// A controller model: its controls, by name, and the action of each.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Profile {
    /// The schema of the format, for editors.
    #[serde(rename = "$schema", default, skip_serializing_if = "Option::is_none")]
    pub schema: Option<String>,
    /// The model, as the settings show it.
    pub name: String,
    /// The controller is the MIDI port whose name holds one of these (case aside); of
    /// several models, the one whose name is the longest.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ports: Vec<String>,
    /// The code that speaks to the controller, when it does more than notes and controllers
    /// lit by their own values: its screens, meters, colours, HID reports.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub driver: Option<String>,
    /// Where the mapping comes from, when it is not Prisme's own.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub credits: String,
    /// Tried on the controller itself.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub verified: bool,
    /// Another profile for the ports of a model, offered in the settings, never found by
    /// itself.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub variant: bool,
    /// Steps in a turn of its jog wheels.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub jog_steps: Option<f64>,
    /// The MIDI channel of each deck, from deck 1 (`"deck"`: the deck's controls'), and others
    /// a deck's controls name (`"pads": [7, 9]`). Without `"deck"`, each side has a channel and
    /// changes decks by a key.
    #[serde(default, skip_serializing_if = "IndexMap::is_empty")]
    pub channels: IndexMap<String, Vec<u8>>,
    /// Its halves, each driving one deck at a time.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sides: Vec<Side>,
    /// The controls of each side, their actions the deck's (`play`).
    #[serde(default, skip_serializing_if = "IndexMap::is_empty")]
    pub deck: IndexMap<String, Key>,
    /// The pages of a control repeated (a side's pads): its actions in each page, in order,
    /// the first page shown first.
    #[serde(default, skip_serializing_if = "IndexMap::is_empty")]
    pub pages: IndexMap<String, PageSets>,
    /// Pages many models share, by name (see [`layouts`]): those of the controls the profile has.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub layouts: Vec<String>,
    /// The controls of no side: mixer, library, effects.
    #[serde(default, skip_serializing_if = "IndexMap::is_empty")]
    pub controls: IndexMap<String, Key>,
    /// The values of its lights by state, for those that do not tell their own.
    #[serde(default, skip_serializing_if = "LightValues::is_empty")]
    pub lights: LightValues,
    /// The controls the DJ learnt on it, by name: before all the others, on top of them.
    #[serde(default, skip_serializing_if = "IndexMap::is_empty")]
    pub learnt: IndexMap<String, Key>,
    /// The actions the DJ took off it: none of its controls drives them but those learnt.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub off: Vec<String>,
}

/// The layouts of pads the models of a maker share, by name: the pages of their controls, by name.
fn layouts() -> &'static IndexMap<String, IndexMap<String, PageSets>> {
    static LAYOUTS: OnceLock<IndexMap<String, IndexMap<String, PageSets>>> = OnceLock::new();
    LAYOUTS.get_or_init(|| serde_json::from_str(include_str!("layouts.json")).expect("the layouts read"))
}

/// The actions of a control (a row of pads) in each page, in order; `null` where it does nothing.
pub type Pages = IndexMap<String, Vec<Option<Entry>>>;

/// The pages of a control: one set, or several, each turned by keys of its own; where none
/// gives it an action, it does its own.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum PageSets {
    One(Pages),
    Several(Vec<Pages>),
}

impl PageSets {
    pub fn sets(&self) -> &[Pages] {
        match self {
            PageSets::One(pages) => std::slice::from_ref(pages),
            PageSets::Several(sets) => sets,
        }
    }
}

/// A half of a controller: the decks it drives, the first at first.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Side {
    pub name: String,
    pub decks: Vec<u8>,
    /// Its MIDI channel, when the decks have none of their own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channel: Option<u8>,
}

/// One number, or one per control of a row (a side's eight pads).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum Numbers {
    One(u8),
    Row(Vec<u8>),
}

impl Numbers {
    fn all(&self) -> &[u8] {
        match self {
            Numbers::One(n) => std::slice::from_ref(n),
            Numbers::Row(row) => row,
        }
    }
}

/// A MIDI channel, or the name of a list of `channels` (one per deck).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum Channel {
    Number(u8),
    Named(String),
}

/// An action, or several driven together.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum Actions {
    One(String),
    Several(Vec<String>),
}

impl Actions {
    fn all(&self) -> &[String] {
        match self {
            Actions::One(action) => std::slice::from_ref(action),
            Actions::Several(actions) => actions,
        }
    }
}

/// An action after a while: the action alone, or with its time.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum Later {
    Action(String),
    Timed {
        #[serde(rename = "do")]
        action: String,
        ms: u32,
    },
}

impl Later {
    fn parts(&self, default_ms: u32) -> (&str, u32) {
        match self {
            Later::Action(action) => (action, default_ms),
            Later::Timed { action, ms } => (action, *ms),
        }
    }
}

/// Another action for a key pressed while the control `with` is held.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ChordKey {
    pub with: String,
    #[serde(rename = "do")]
    pub action: String,
}

/// What a control does while shift is held: its action alone, read as the control reads its
/// own, or with gestures of its own.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum Shifted {
    Actions(Actions),
    Key(Box<Key>),
}

impl Key {
    /// A control the DJ learnt: where it is, and what it does in its layer.
    pub fn learnt(binding: &ProfileControl) -> Key {
        let channel = |c: u8| (c > 0).then_some(Channel::Number(c));
        let mut key = Key::default();
        match binding.control {
            Control::Note(m) => (key.note, key.channel) = (Some(Numbers::One(m.number)), channel(m.channel)),
            Control::ControlChange(m) => {
                (key.cc, key.channel) = (Some(Numbers::One(m.number)), channel(m.channel))
            }
            Control::PitchBend(m) => (key.pitch_bend, key.channel) = (true, channel(m.channel)),
            Control::Hid(field) => key.hid = Some(field),
        }
        let mut layer = Key {
            label: binding.name.clone(),
            encoding: binding.encoding.is_relative().then_some(binding.encoding),
            fine: binding.fine,
            invert: binding.invert,
            scale: (binding.scale != 1.0).then_some(binding.scale),
            step: binding.step,
            set: binding.set,
            latch: binding.latch,
            held: binding.held,
            once: binding.once,
            in_unit: binding.in_unit,
            light: binding.light.clone(),
            ..Key::default()
        };
        let later = |hold: &Option<Hold>| {
            hold.as_ref().map(|h| Later::Timed { action: h.target.as_str().to_owned(), ms: h.ms })
        };
        (layer.hold, layer.double) = (later(&binding.hold), later(&binding.double));
        let mut actions: Vec<String> =
            std::iter::once(&binding.target).chain(&binding.also).map(|t| t.as_str().to_owned()).collect();
        let action =
            if actions.len() == 1 { Actions::One(actions.remove(0)) } else { Actions::Several(actions) };
        match (&binding.down, binding.on_value) {
            (Some(left), _) => {
                (layer.left, layer.right) =
                    (Some(left.as_str().to_owned()), Some(binding.target.as_str().to_owned()))
            }
            (None, Some(value)) => {
                layer.positions.insert(value.to_string(), Shifted::Actions(action));
            }
            (None, None) => layer.action = Some(action),
        }
        match &binding.shift {
            Shift::None => Key {
                note: key.note,
                cc: key.cc,
                pitch_bend: key.pitch_bend,
                channel: key.channel,
                hid: key.hid,
                ..layer
            },
            Shift::Any => Key { shift: Some(Shifted::Key(Box::new(layer))), ..key },
            Shift::Named(name) => {
                key.while_held.insert(name.clone(), Shifted::Key(Box::new(layer)));
                key
            }
        }
    }
}

impl Shifted {
    /// The control `key` is while shift is held: read as `key` is, but for what it changes.
    fn of(&self, key: &Key) -> Key {
        let read = Key {
            label: key.label.clone(),
            encoding: key.encoding,
            fine: key.fine,
            invert: key.invert,
            scale: key.scale,
            step: key.step,
            light: key.light.clone(),
            ..Default::default()
        };
        match self {
            Shifted::Actions(actions) => Key { action: Some(actions.clone()), ..read },
            Shifted::Key(own) => Key {
                label: own.label.clone().or(read.label),
                encoding: own.encoding.or(read.encoding),
                fine: own.fine.or(read.fine),
                invert: own.invert || read.invert,
                scale: own.scale.or(read.scale),
                step: own.step.or(read.step),
                light: lit(&read.light, &own.light),
                ..(**own).clone()
            },
        }
    }
}

/// A page's action of a pad: the action alone, or with its gestures.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum Entry {
    Action(String),
    Key(Box<Key>),
}

/// A control: where it is (a plain MIDI controller's note or controller; a driver's controls
/// have none), and what it does.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Key {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<Numbers>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cc: Option<Numbers>,
    /// The channel's pitch bend.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub pitch_bend: bool,
    /// A field of a HID controller's reports its driver names not (a control learnt).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hid: Option<Field>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channel: Option<Channel>,
    /// What it is called on the controller, as printed there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// Its action, or its actions together.
    #[serde(rename = "do", default, skip_serializing_if = "Option::is_none")]
    pub action: Option<Actions>,
    /// What it does while shift is held: its action, or its own gestures.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shift: Option<Shifted>,
    /// Its action held down a while.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hold: Option<Later>,
    /// Its action pressed twice in a row.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub double: Option<Later>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chord: Option<ChordKey>,
    /// A shift key's action pressed and let go alone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alone: Option<String>,
    /// An encoder pressing keys: a step to the left presses this one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub left: Option<String>,
    /// … and a step to the right this one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub right: Option<String>,
    /// A switch, or a knob in steps: the action of each of its values (`"127"`), or of a
    /// range of them (`"13-46"`).
    #[serde(default, skip_serializing_if = "IndexMap::is_empty")]
    pub positions: IndexMap<String, Shifted>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub encoding: Option<Encoding>,
    /// The controller number of the low half of a 14-bit control.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fine: Option<u8>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub invert: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scale: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub set: Option<FaderSet>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub latch: bool,
    /// A page key showing its page while held.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub held: bool,
    /// A page key showing its page for one press of a pad.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub once: bool,
    /// A knob the controller applies itself to what plays on its own sound card (HEADPHONES MIX,
    /// MASTER LEVEL): it drives its action only while that plays elsewhere.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub in_unit: bool,
    /// A page key pressed while its page shows: back to the first page.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub toggle: bool,
    /// What it does while a key doing `shift.<name>` is held, by that name.
    #[serde(rename = "while", default, skip_serializing_if = "IndexMap::is_empty")]
    pub while_held: IndexMap<String, Shifted>,
    #[serde(default, skip_serializing_if = "LightValues::is_empty")]
    pub light: LightValues,
    /// The action whose state its light shows, when it is not its own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shows: Option<String>,
    /// A level it shows: its value, or its LED lit from a share of the level.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub meter: Option<MeterKey>,
    /// A value it shows: a fader's position on its ring of lights, a deck's track.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ring: Option<RingKey>,
}

/// A level a control shows: of a deck (`"deck"` on a side, `"deck1"`), or `main`,
/// `main.left`, `main.right`; as its value from `min` to `max`, or one of `steps`, `clip` a
/// while after it reached full scale; or, an LED (`from`), lit from that share of the level up.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MeterKey {
    pub of: String,
    /// `"vu"`: on the scale of Mixxx's meters, as most controllers' scripts show it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scale: Option<MeterScale>,
    /// The level raised to this, in place of a scale.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub curve: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<u8>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub steps: Vec<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clip: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<f32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum MeterScale {
    Vu,
}

/// A value a control shows from `min` to `max`: a fader's position (its action's, `pitch` on
/// a side), or a deck's track's `position` or record's `turn`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RingKey {
    pub of: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<u8>,
}

/// Where the controls of a part of the profile are read: on a side and its deck, or on none.
#[derive(Clone, Copy)]
struct Unit<'l> {
    side: Option<&'l Side>,
    deck: Option<u8>,
    /// The side's other decks share its controls: they drive the deck it is on.
    switched: bool,
    /// The layer of the side's shift, or of the controller's.
    shift: &'l Shift,
    /// The controls its driver names, and how it speaks, for a controller whose driver does.
    hardware: Option<&'l Hardware>,
}

impl Unit<'_> {
    /// The light of `control`: itself on a MIDI controller and for a light of a HID one, the
    /// field of its LED for a HID key (none for a key without).
    fn light_of(&self, control: Control) -> Option<Control> {
        match (control, self.hardware.and_then(|h| h.hid.as_ref())) {
            (Control::Hid(field), Some(hid)) if hid.outputs.iter().any(|o| o.report == field.report) => {
                Some(control)
            }
            (Control::Hid(_), Some(hid)) => hid.led(control),
            _ => Some(control),
        }
    }

    /// Where its pages are kept: a side changing decks by a key keeps its pages over its decks;
    /// a deck with a channel of its own has its own.
    fn scope(&self) -> Option<String> {
        match (self.side, self.deck) {
            (Some(side), Some(_)) if self.switched => Some(side.name.clone()),
            (_, Some(deck)) => Some(format!("deck{deck}")),
            _ => None,
        }
    }
}

impl Profile {
    /// The profile the controllers run on: each deck's controls on its channel, a side's that
    /// changes decks in its deck's mode, a pad in its page's.
    /// The profile `text` holds.
    pub fn read(text: &str) -> Result<Profile, String> {
        serde_json::from_str(text).map_err(|e| e.to_string())
    }

    /// The profile with the pages of its layouts written out, its own first.
    fn laid_out(&self) -> Result<Profile, Vec<String>> {
        let mut profile = Profile { layouts: Vec::new(), ..self.clone() };
        let mut problems = Vec::new();
        for name in &self.layouts {
            let Some(layout) = layouts().get(name) else {
                problems.push(format!("no layout {name}"));
                continue;
            };
            let mut used = false;
            for (control, pages) in layout {
                if self.deck.contains_key(control) || self.controls.contains_key(control) {
                    profile.pages.entry(control.clone()).or_insert_with(|| pages.clone());
                    used = true;
                }
            }
            if !used {
                problems.push(format!("layout {name} is of no control"));
            }
        }
        if problems.is_empty() {
            Ok(profile)
        } else {
            Err(problems)
        }
    }

    /// The model the controllers run on, read from it.
    pub fn model(&self) -> Result<Model, Vec<String>> {
        if !self.layouts.is_empty() {
            return self.laid_out()?.model();
        }
        let mut compiled = Compiled::default();
        let mut problems = Vec::new();
        let hardware = self.driver.as_deref().and_then(|d| driver::hardware(d, &self.name));
        let hardware = hardware.as_ref();
        let side_shift = self.deck.values().any(|k| k.action.as_ref().is_some_and(|a| a.all() == ["shift"]));
        let shifts: Vec<Shift> = self
            .sides
            .iter()
            .map(|s| if side_shift { Shift::Named(s.name.clone()) } else { Shift::Any })
            .collect();
        let switched = !self.channels.contains_key("deck");
        if !self.deck.is_empty() && self.sides.is_empty() {
            problems.push("deck controls with no sides".to_owned());
        }
        for (side, shift) in self.sides.iter().zip(&shifts) {
            if switched && side.channel.is_none() && hardware.is_none() {
                problems.push(format!("side {} has no channel, and the decks none", side.name));
            }
            if switched && side.decks.len() > 1 {
                let modes = side.decks.iter().map(u8::to_string).collect();
                compiled.groups.push(ModeGroup { group: deck_group(side), modes });
            }
            for &deck in &side.decks {
                let unit = Unit {
                    side: Some(side),
                    deck: Some(deck),
                    switched: switched && side.decks.len() > 1,
                    shift,
                    hardware,
                };
                self.page_groups(&mut compiled.groups, unit.scope().as_deref());
            }
            for &deck in &side.decks {
                let unit = Unit {
                    side: Some(side),
                    deck: Some(deck),
                    switched: switched && side.decks.len() > 1,
                    shift,
                    hardware,
                };
                for (name, key) in &self.deck {
                    self.compile(&mut compiled, &mut problems, unit, name, key);
                }
            }
        }
        self.page_groups(&mut compiled.groups, None);
        for name in
            self.pages.keys().filter(|n| !self.deck.contains_key(*n) && !self.controls.contains_key(*n))
        {
            problems.push(format!("pages of {name}, which is no control"));
        }
        let unit = Unit { side: None, deck: None, switched: false, shift: &Shift::Any, hardware };
        for (name, key) in &self.controls {
            self.compile(&mut compiled, &mut problems, unit, name, key);
        }
        compiled.controls.retain(|c| !self.off.iter().any(|off| off == c.target.as_str()));
        let mut learnt = Compiled::default();
        for (name, key) in &self.learnt {
            self.compile(&mut learnt, &mut problems, unit, name, key);
        }
        compiled.controls.splice(0..0, learnt.controls);
        if !problems.is_empty() {
            return Err(problems);
        }
        Ok(Model {
            name: self.name.clone(),
            ports: self.ports.clone(),
            hid: hardware.and_then(|h| h.hid.clone()),
            driver: self.driver.clone(),
            jog_steps_per_turn: self
                .jog_steps
                .or(hardware.and_then(|h| h.jog_steps))
                .unwrap_or(JOG_STEPS_PER_TURN),
            credits: self.credits.clone(),
            verified: self.verified,
            variant: self.variant,
            modes: compiled.groups,
            controls: compiled.controls,
            lights: compiled.lights,
            meters: compiled.meters,
            outputs: compiled.outputs,
        })
    }

    /// The controls `key` is on `unit`, with their actions in each of its pages.
    fn compile(&self, out: &mut Compiled, problems: &mut Vec<String>, unit: Unit, name: &str, key: &Key) {
        let addresses = match self.addresses(unit, name, key) {
            Ok(addresses) => addresses,
            Err(problem) => return problems.push(format!("{name}: {problem}")),
        };
        let mut when = Vec::new();
        if let (true, Some(side), Some(deck)) = (unit.switched, unit.side, unit.deck) {
            when.push(When { group: deck_group(side), mode: deck.to_string() });
        }
        if key.toggle {
            return self.compile_toggle(out, problems, unit, name, key, &addresses, &when);
        }
        let sets = self.pages.get(name).map_or(&[][..], PageSets::sets);
        let own = key.action.is_some()
            || !key.positions.is_empty()
            || key.left.is_some()
            || key.shift.is_some()
            || !key.while_held.is_empty()
            || key.shows.is_some()
            || key.meter.is_some()
            || key.ring.is_some();
        for pages in sets {
            let group = self.page_group(pages, unit.scope().as_deref());
            for (page, entries) in pages {
                if entries.len() > addresses.len() {
                    problems.push(format!(
                        "{name}: page {page} has {} actions for {} controls",
                        entries.len(),
                        addresses.len()
                    ));
                }
                let mut when = when.clone();
                when.push(When { group: group.clone(), mode: page.clone() });
                for (&control, entry) in addresses.iter().zip(entries) {
                    let paged = match entry {
                        // a key with nothing to do in its page, and nothing else, shows dark there
                        None if control.is_key() && sets.len() == 1 && !own => {
                            self.dark(out, unit, control, key, &group, page, &when);
                            continue;
                        }
                        None => continue,
                        Some(Entry::Action(action)) => Shifted::Actions(Actions::One(action.clone())).of(key),
                        Some(Entry::Key(own)) => Shifted::Key(own.clone()).of(key),
                    };
                    Binder::new(self, unit, name, problems).bind(out, control, &paged, &when);
                }
            }
        }
        if sets.is_empty() || own {
            for &control in &addresses {
                Binder::new(self, unit, name, problems).bind(out, control, key, &when);
            }
        }
    }

    /// `control`'s light dark in `page` of `group`, where it does nothing.
    #[allow(clippy::too_many_arguments)]
    fn dark(
        &self,
        out: &mut Compiled,
        unit: Unit,
        control: Control,
        key: &Key,
        group: &str,
        page: &str,
        when: &[When],
    ) {
        let dark = lit(&self.lights, &key.light).value(OFF).into_owned();
        let values = [(ON.to_owned(), dark.clone()), (OFF.to_owned(), dark)].into_iter().collect();
        let target = TargetId::from(format!("mode.{group}.{page}"));
        if let Some(control) = unit.light_of(control) {
            let when = when.to_vec();
            let palette = unit.hardware.map(|h| h.palette_of(control).clone()).unwrap_or_default();
            out.lights.push(ProfileLight { target, control, when, palette, values });
        }
    }

    /// A page key that goes back to the first page from its own: in each page of its group, the
    /// page it shows next, in each layer; lit while its own page shows, unless it tells otherwise.
    #[allow(clippy::too_many_arguments)]
    fn compile_toggle(
        &self,
        out: &mut Compiled,
        problems: &mut Vec<String>,
        unit: Unit,
        name: &str,
        key: &Key,
        addresses: &[Control],
        when: &[When],
    ) {
        let page_of = |actions: Option<&Actions>| match actions.map(Actions::all) {
            Some([action]) => action.strip_prefix("page.").map(str::to_owned),
            _ => None,
        };
        let shifted = match &key.shift {
            Some(Shifted::Actions(actions)) => page_of(Some(actions)),
            _ => None,
        };
        let Some(own) = page_of(key.action.as_ref()) else {
            return problems.push(format!("{name}: a toggle shows a page"));
        };
        let in_scope = |control: &String| match unit.deck {
            Some(_) => self.deck.contains_key(control),
            None => self.controls.contains_key(control),
        };
        let mut in_scope_sets =
            self.pages.iter().filter(|(c, _)| in_scope(c)).flat_map(|(_, sets)| sets.sets());
        let Some(pages) = in_scope_sets.find(|pages| pages.contains_key(&own)) else {
            return problems.push(format!("{name}: no page {own} here"));
        };
        let group = self.page_group(pages, unit.scope().as_deref());
        let first = pages.keys().next().cloned().unwrap_or_default();
        let next = |shown: &str, page: &str| if shown == page { first.clone() } else { page.to_owned() };
        for shown in pages.keys() {
            let in_page = Key {
                action: Some(Actions::One(format!("page.{}", next(shown, &own)))),
                shift: shifted
                    .as_ref()
                    .map(|s| Shifted::Actions(Actions::One(format!("page.{}", next(shown, s))))),
                toggle: false,
                shows: key.shows.clone().or_else(|| Some(format!("page.{own}"))),
                ..key.clone()
            };
            let mut when = when.to_vec();
            when.push(When { group: group.clone(), mode: shown.clone() });
            for &control in addresses {
                Binder::new(self, unit, name, problems).bind(out, control, &in_page, &when);
            }
        }
    }

    /// Where `key`, named `name`, is on `unit`: its notes or controllers on its channel, or the
    /// controls its driver names so.
    fn addresses(&self, unit: Unit, name: &str, key: &Key) -> Result<Vec<Control>, String> {
        if let Some(field) = key.hid {
            return Ok(vec![Control::Hid(field)]);
        }
        let addressed = key.note.is_some() || key.cc.is_some() || key.pitch_bend;
        if let (false, Some(hardware)) = (addressed, unit.hardware) {
            let side = unit.side.map_or("", |s| s.name.as_str());
            return hardware
                .controls(side, name)
                .ok_or_else(|| format!("{} has no control {name}", self.name));
        }
        let channel = match (&key.channel, unit.deck) {
            (Some(Channel::Number(channel)), _) => *channel,
            (Some(Channel::Named(list)), Some(deck)) => self.channel_of(list, deck)?,
            (Some(Channel::Named(list)), None) => {
                return Err(format!("channel {list} is a deck's, on no deck"))
            }
            (None, Some(deck)) => match unit.side.and_then(|s| s.channel) {
                Some(channel) if unit.switched || !self.channels.contains_key("deck") => channel,
                _ => self.channel_of("deck", deck)?,
            },
            (None, None) => 0,
        };
        if channel > 15 {
            return Err(format!("channel {channel} is above 15"));
        }
        let numbers = |numbers: &Numbers, make: fn(u8, u8) -> Control| -> Vec<Control> {
            numbers.all().iter().map(|&n| make(channel, n)).collect()
        };
        match (&key.note, &key.cc, key.pitch_bend) {
            (Some(notes), None, false) => Ok(numbers(notes, Control::note)),
            (None, Some(ccs), false) => Ok(numbers(ccs, Control::control_change)),
            (None, None, true) => Ok(vec![Control::pitch_bend(channel)]),
            (None, None, false) => Err("no note, controller or pitch bend".to_owned()),
            _ => Err("more than one of note, controller and pitch bend".to_owned()),
        }
    }

    fn channel_of(&self, list: &str, deck: u8) -> Result<u8, String> {
        let channels = self.channels.get(list).ok_or_else(|| format!("no channels {list}"))?;
        channels
            .get(usize::from(deck).wrapping_sub(1))
            .copied()
            .ok_or_else(|| format!("channels {list} have none for deck {deck}"))
    }

    /// Whether the control `name` is a key other controls are pressed with (a chord's).
    fn is_chord_key(&self, name: &str) -> bool {
        let chorded = |key: &Key| key.chord.as_ref().is_some_and(|chord| chord.with == name);
        let in_pages =
            self.pages.values().flat_map(PageSets::sets).flat_map(|pages| pages.values().flatten().flatten());
        self.deck.values().chain(self.controls.values()).any(chorded)
            || in_pages.into_iter().any(|entry| matches!(entry, Entry::Key(key) if chorded(key)))
    }

    /// The first control `name` is on `unit` (the unit's own, else the controller's).
    fn chord_key(&self, unit: Unit, name: &str) -> Option<Control> {
        let key = match unit.side {
            Some(_) => self.deck.get(name).or_else(|| self.controls.get(name)),
            None => self.controls.get(name),
        }?;
        let unit = if self.deck.contains_key(name) { unit } else { Unit { side: None, deck: None, ..unit } };
        self.addresses(unit, name, key).ok()?.first().copied()
    }

    /// The actions `action` names on `unit`: a deck's for a side's control, a page chosen (of
    /// every control of the unit that has it) or a deck, the side's shift.
    fn targets_of(&self, unit: Unit, action: &str) -> Result<Vec<TargetId>, String> {
        if let Some(page) = action.strip_prefix("page.") {
            return self.page_targets(page, unit);
        }
        self.target(unit, action).map(|target| vec![target])
    }

    fn target(&self, unit: Unit, action: &str) -> Result<TargetId, String> {
        let id = match (unit.side, unit.deck) {
            (Some(side), Some(deck)) => match action {
                "shift" => match unit.shift {
                    Shift::Named(name) => format!("shift.{name}"),
                    _ => "shift".to_owned(),
                },
                "deck.first" | "deck.second" => {
                    let at = usize::from(action == "deck.second");
                    let chosen =
                        side.decks.get(at).ok_or_else(|| format!("side {} has no second deck", side.name))?;
                    format!("mode.{}.{chosen}", deck_group(side))
                }
                "deck.next" => {
                    let at = side.decks.iter().position(|&d| d == deck).unwrap_or(0);
                    let next = side.decks[(at + 1) % side.decks.len()];
                    format!("mode.{}.{next}", deck_group(side))
                }
                _ if action.starts_with("deck.") => {
                    let chosen = &action["deck.".len()..];
                    if !side.decks.iter().any(|d| d.to_string() == chosen) {
                        return Err(format!("deck {chosen} is not one of side {}", side.name));
                    }
                    format!("mode.{}.{chosen}", deck_group(side))
                }
                _ if action.contains("{deck}") => action.replace("{deck}", &deck.to_string()),
                _ if action.starts_with("shift.") => format!("{action}-{}", side.name),
                _ if NO_DECKS.contains(&action.split('.').next().unwrap_or("")) => action.to_owned(),
                _ => format!("deck{deck}.{action}"),
            },
            _ => action.to_owned(),
        };
        let target = TargetId::from(id);
        if let (Some(Target::Mode { group, mode }), false) = (target.target(), action.starts_with("deck.")) {
            return Err(format!("mode.{group}.{mode} is the profile's own: name a page or a deck"));
        }
        Ok(target)
    }

    /// The mode targets showing `page` on `unit`: of every control of its scope having it.
    fn page_targets(&self, page: &str, unit: Unit) -> Result<Vec<TargetId>, String> {
        let scope = unit.scope();
        let in_scope = |name: &String| match unit.deck {
            Some(_) => self.deck.contains_key(name),
            None => self.controls.contains_key(name),
        };
        let mut groups: Vec<String> = self
            .pages
            .iter()
            .filter(|(name, _)| in_scope(name))
            .flat_map(|(_, sets)| sets.sets())
            .filter(|pages| pages.contains_key(page))
            .map(|pages| self.page_group(pages, scope.as_deref()))
            .collect();
        groups.sort();
        groups.dedup();
        if groups.is_empty() {
            return Err(format!("no page {page} here"));
        }
        Ok(groups.into_iter().map(|group| TargetId::from(format!("mode.{group}.{page}"))).collect())
    }

    /// The group of a set of `pages` in `scope` (see [`Unit::scope`]): the controls of a scope
    /// with the same pages turn them together.
    fn page_group(&self, pages: &Pages, scope: Option<&str>) -> String {
        let pages = pages.keys().map(String::as_str).collect::<Vec<_>>().join("-");
        match scope {
            Some(scope) => format!("page-{pages}-{scope}"),
            None => format!("page-{pages}"),
        }
    }

    /// The groups of the pages of the controls of `scope` (of none: of the controller), each
    /// once, in its first page at first.
    fn page_groups(&self, groups: &mut Vec<ModeGroup>, scope: Option<&str>) {
        let controls = if scope.is_some() { &self.deck } else { &self.controls };
        let sets =
            self.pages.iter().filter(|(name, _)| controls.contains_key(*name)).flat_map(|(_, s)| s.sets());
        for pages in sets {
            let group = self.page_group(pages, scope);
            if !groups.iter().any(|g| g.group == group) {
                groups.push(ModeGroup { group, modes: pages.keys().cloned().collect() });
            }
        }
    }
}

/// What binds a control of a profile on a unit to its actions, and the problems it meets.
struct Binder<'b> {
    profile: &'b Profile,
    unit: Unit<'b>,
    name: &'b str,
    problems: &'b mut Vec<String>,
}

impl<'b> Binder<'b> {
    fn new(profile: &'b Profile, unit: Unit<'b>, name: &'b str, problems: &'b mut Vec<String>) -> Self {
        Self { profile, unit, name, problems }
    }

    fn problem(&mut self, problem: impl std::fmt::Display) {
        self.problems.push(format!("{}: {problem}", self.name));
    }

    /// The targets of `action`, the problem noted when there is none.
    fn of(&mut self, action: &str) -> Vec<TargetId> {
        match self.profile.targets_of(self.unit, action) {
            Ok(targets) => targets,
            Err(problem) => {
                self.problem(problem);
                Vec::new()
            }
        }
    }

    /// The one target of `action`, for a gesture that drives one.
    fn target(&mut self, action: &str) -> Option<TargetId> {
        let mut targets = self.of(action);
        if targets.len() > 1 {
            self.problem(format_args!("{action} is several actions, where one is driven"));
        }
        (!targets.is_empty()).then(|| targets.swap_remove(0))
    }

    /// The targets of `actions`: the first, and the others it drives along.
    fn targets(&mut self, actions: &[String]) -> Option<(TargetId, Vec<TargetId>)> {
        let mut targets: Vec<TargetId> = actions.iter().flat_map(|a| self.of(a)).collect();
        (!targets.is_empty()).then(|| {
            let first = targets.remove(0);
            (first, targets)
        })
    }

    /// The values of `key`'s light on its deck: in the deck's colour, if its driver gives decks
    /// colours of their own.
    fn light(&self, key: &Key) -> LightValues {
        let values = lit(&self.profile.lights, &key.light);
        match (self.unit.deck, self.unit.hardware.and_then(|h| h.deck_light)) {
            (Some(deck), Some(deck_light)) => values.map(|value| deck_light(deck, value)),
            _ => values,
        }
    }

    fn later(&mut self, later: &Option<Later>, default_ms: u32) -> Option<Hold> {
        let (action, ms) = later.as_ref()?.parts(default_ms);
        Some(Hold { ms, target: self.target(action)? })
    }

    /// The mappings of `key` on `control`, in its first layer and while shift is held.
    fn bind(mut self, out: &mut Compiled, control: Control, key: &Key, when: &[When]) {
        let start = out.controls.len();
        self.bind_layer(out, control, key, when, Shift::None);
        if let Some(shifted) = &key.shift {
            let layer = if is_shift_key(key) { Shift::None } else { self.unit.shift.clone() };
            self.bind_layer(out, control, &shifted.of(key), when, layer);
        }
        for (modifier, held) in &key.while_held {
            let layer = match self.unit.side {
                Some(side) => Shift::Named(format!("{modifier}-{}", side.name)),
                None => Shift::Named(modifier.clone()),
            };
            self.bind_layer(out, control, &held.of(key), when, layer);
        }
        let shows = key.shows.is_some() || key.meter.is_some() || key.ring.is_some();
        if out.controls.len() == start
            && key.action.is_none()
            && !shows
            && !self.profile.is_chord_key(self.name)
        {
            self.problem("does nothing");
        }
    }

    /// The mappings of `key` on `control` in `layer`: its action and gestures, its switch's
    /// positions, its steps pressing keys; in its first layer, the light it shows of another.
    fn bind_layer(&mut self, out: &mut Compiled, control: Control, key: &Key, when: &[When], layer: Shift) {
        let base = ProfileControl {
            control,
            name: key.label.clone(),
            encoding: key.encoding.unwrap_or_default(),
            fine: key.fine,
            when: when.to_vec(),
            invert: key.invert,
            light: self.light(key),
            scale: key.scale.unwrap_or(1.0),
            step: key.step,
            unlit: key.shows.is_some(),
            shift: layer,
            palette: self.unit.hardware.map(|h| h.palette_of(control).clone()).unwrap_or_default(),
            ..Default::default()
        };
        if let Some((target, also)) = key.action.as_ref().and_then(|a| self.targets(a.all())) {
            let chord =
                key.chord.as_ref().and_then(|chord| match self.profile.chord_key(self.unit, &chord.with) {
                    Some(with) => Some(Chord { with, target: self.target(&chord.action)? }),
                    None => {
                        self.problem(format_args!("chord with {}, which is no control here", chord.with));
                        None
                    }
                });
            out.controls.push(ProfileControl {
                target,
                also,
                hold: self.later(&key.hold, HOLD_MS),
                double: self.later(&key.double, DOUBLE_MS),
                chord,
                alone: key.alone.as_deref().and_then(|a| self.target(a)),
                set: key.set,
                latch: key.latch,
                held: key.held,
                once: key.once,
                in_unit: key.in_unit,
                ..base.clone()
            });
        }
        match (&key.left, &key.right) {
            (Some(left), Some(right)) => {
                if let (Some(left), Some(right)) = (self.target(left), self.target(right)) {
                    out.controls.push(ProfileControl { target: right, down: Some(left), ..base.clone() });
                }
            }
            (None, None) => {}
            _ => self.problem("an encoder pressing keys needs both left and right"),
        }
        for (values, position) in &key.positions {
            let Some(values) = values_of(values) else {
                self.problem(format_args!("position {values} is no value nor range of values"));
                continue;
            };
            let position = position.of(key);
            let Some((target, also)) = position.action.as_ref().and_then(|a| self.targets(a.all())) else {
                continue;
            };
            // a knob in steps has no light of its own; a switch's key may have one
            let unlit = base.unlit || !control.is_key();
            let light = if position.light.is_empty() { base.light.clone() } else { self.light(&position) };
            for value in values {
                out.controls.push(ProfileControl {
                    target: target.clone(),
                    also: also.clone(),
                    on_value: Some(value),
                    set: position.set,
                    light: light.clone(),
                    unlit,
                    ..base.clone()
                });
            }
        }
        let shown = key.shows.as_deref().filter(|_| base.shift.is_none());
        if let (Some(shown), Some(light)) = (shown.and_then(|a| self.target(a)), self.unit.light_of(control))
        {
            let values = base.light.clone();
            let when = base.when.clone();
            out.lights.push(ProfileLight {
                target: shown,
                control: light,
                when,
                palette: self.unit.hardware.map(|h| h.palette_of(light).clone()).unwrap_or_default(),
                values,
            });
        }
        if base.shift.is_none() {
            if let Some(meter) = &key.meter {
                self.meter(out, control, meter, &base);
            }
            if let Some(ring) = &key.ring {
                self.ring(out, control, ring, &base.when);
            }
        }
    }

    /// The source of a value shown on a side's control: its deck's (`deck`, `turn`,
    /// `pitch`), or as written.
    fn source(&self, of: &str) -> String {
        match self.unit.deck {
            Some(deck) if of == "deck" => format!("deck{deck}"),
            Some(deck)
                if !of.starts_with("deck") && !NO_DECKS.contains(&of.split('.').next().unwrap_or("")) =>
            {
                format!("deck{deck}.{of}")
            }
            _ => of.to_owned(),
        }
    }

    fn meter(&mut self, out: &mut Compiled, control: Control, meter: &MeterKey, base: &ProfileControl) {
        let Some(light) = self.unit.light_of(control) else {
            return self.problem("a meter on a key without a light");
        };
        let on = match meter.from {
            Some(from) => {
                MeterOn::Leds { leds: vec![MeterLed { control: light, from, values: base.light.clone() }] }
            }
            None => MeterOn::Control {
                control: light,
                min: meter.min.unwrap_or(0),
                max: meter.max.unwrap_or(127),
                steps: meter.steps.clone(),
                clip: meter.clip,
            },
        };
        out.meters.push(Meter {
            source: self.source(&meter.of),
            on,
            curve: meter.curve.unwrap_or(1.0),
            vu: meter.scale == Some(MeterScale::Vu),
            when: base.when.clone(),
        });
    }

    fn ring(&mut self, out: &mut Compiled, control: Control, ring: &RingKey, when: &[When]) {
        let Some(light) = self.unit.light_of(control) else {
            return self.problem("a ring on a key without a light");
        };
        out.outputs.push(Output {
            source: self.source(&ring.of).into(),
            control: light,
            min: ring.min.unwrap_or(0),
            max: ring.max.unwrap_or(127),
            when: when.to_vec(),
        });
    }
}

/// The values a position names: `"127"`, or `"13-46"` from the first to the last.
fn values_of(position: &str) -> Option<std::ops::RangeInclusive<u16>> {
    let (first, last) = position.split_once('-').unwrap_or((position, position));
    let (first, last) = (first.trim().parse().ok()?, last.trim().parse().ok()?);
    (first <= last).then_some(first..=last)
}

/// Whether `key` is the shift: its own second layer is read while it is held.
fn is_shift_key(key: &Key) -> bool {
    key.action.as_ref().is_some_and(|a| a.all().iter().any(|a| a == "shift"))
}

/// What a profile is read into.
#[derive(Default)]
struct Compiled {
    groups: Vec<ModeGroup>,
    controls: Vec<ProfileControl>,
    lights: Vec<ProfileLight>,
    meters: Vec<Meter>,
    outputs: Vec<Output>,
}

fn deck_group(side: &Side) -> String {
    format!("deck-{}", side.name)
}

/// The values of `own`, and of `common` for the states it does not name.
fn lit(common: &LightValues, own: &LightValues) -> LightValues {
    common.iter().chain(own.iter()).map(|(state, value)| (state.clone(), value.clone())).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mapping::{Mapping, Mappings};
    use crate::message::Event;
    use crate::reader::Reader;
    use std::collections::BTreeSet;

    fn profile(json: &str) -> Profile {
        serde_json::from_str(json).expect("a profile")
    }

    /// The actions the presses of `notes` (channel, number) drive in turn, on a controller run
    /// by `profile`.
    fn pressed(profile: &Model, notes: &[(u8, u8)]) -> Vec<String> {
        let mappings = Mappings::from(profile.mappings("C").collect::<Vec<Mapping>>());
        let mut reader = Reader::default();
        reader.set_modes("C", profile.first_modes());
        let mut driven = Vec::new();
        for &(channel, number) in notes {
            for raw in [127, 0] {
                let event = Event { control: Control::note(channel, number), raw };
                if let Some((mapping, _)) = reader.read(&mappings, "C", event) {
                    if raw > 0 {
                        driven.push(mapping.target.as_str().to_owned());
                    }
                }
            }
        }
        driven
    }

    #[test]
    fn a_deck_control_is_on_each_decks_channel() {
        let profile = profile(
            r#"{ "name": "C", "channels": { "deck": [0, 1, 2, 3] },
                 "sides": [{ "name": "left", "decks": [1, 3] }, { "name": "right", "decks": [2, 4] }],
                 "deck": { "play": { "note": 11, "do": "play" }, "load": { "note": 70, "do": "library.load{deck}" } },
                 "controls": { "quantize": { "note": 92, "do": "general.quantize" } } }"#,
        )
        .model()
        .unwrap();
        assert!(profile.modes.is_empty());
        let notes = [(0, 11), (1, 11), (2, 11), (3, 11), (2, 70), (0, 92)];
        let driven = pressed(&profile, &notes);
        let expected =
            ["deck1.play", "deck2.play", "deck3.play", "deck4.play", "library.load3", "general.quantize"];
        assert_eq!(driven, expected);
    }

    #[test]
    fn a_side_on_one_channel_changes_decks_by_a_key() {
        let profile = profile(
            r#"{ "name": "C", "sides": [{ "name": "left", "decks": [1, 3], "channel": 0 }],
                 "deck": { "play": { "note": 11, "do": "play" }, "switch": { "note": 50, "do": "deck.next" } } }"#,
        )
        .model()
        .unwrap();
        let driven = pressed(&profile, &[(0, 11), (0, 50), (0, 11), (0, 50), (0, 11)]);
        assert_eq!(
            driven,
            ["deck1.play", "mode.deck-left.3", "deck3.play", "mode.deck-left.1", "deck1.play"]
        );
    }

    #[test]
    fn page_keys_choose_the_pads_actions() {
        let profile = profile(
            r#"{ "name": "C", "channels": { "deck": [0, 1], "pads": [7, 8] },
                 "sides": [{ "name": "left", "decks": [1] }, { "name": "right", "decks": [2] }],
                 "deck": {
                   "pad": { "note": [0, 1], "channel": "pads" },
                   "cues": { "note": 27, "do": "page.cues" },
                   "roll": { "note": 30, "do": "page.roll" }
                 },
                 "pages": { "pad": {
                   "cues": ["hotcue1", { "do": "hotcue2", "shift": "hotcue2.delete" }],
                   "roll": ["roll1", null]
                 } } }"#,
        )
        .model()
        .unwrap();
        let driven = pressed(&profile, &[(7, 0), (0, 30), (8, 0), (7, 1), (0, 27), (7, 1)]);
        assert_eq!(
            driven,
            [
                "deck1.hotcue1",
                "mode.page-cues-roll-deck1.roll",
                "deck2.hotcue1",
                "mode.page-cues-roll-deck1.cues",
                "deck1.hotcue2"
            ]
        );
    }

    #[test]
    fn a_sides_shift_shifts_its_controls() {
        let profile = profile(
            r#"{ "name": "C", "channels": { "deck": [0, 1] },
                 "sides": [{ "name": "left", "decks": [1] }, { "name": "right", "decks": [2] }],
                 "deck": { "shift": { "note": 63, "do": "shift" }, "play": { "note": 11, "do": "play", "shift": "start" } } }"#,
        )
        .model()
        .unwrap();
        let mappings = Mappings::from(profile.mappings("C").collect::<Vec<Mapping>>());
        let mut reader = Reader::default();
        let mut read = |channel, number, raw| {
            let event = Event { control: Control::note(channel, number), raw };
            reader.read(&mappings, "C", event).map(|(m, _)| m.target.as_str().to_owned())
        };
        read(0, 63, 127);
        assert_eq!(read(0, 11, 127).as_deref(), Some("deck1.start"));
        assert_eq!(read(1, 11, 127).as_deref(), Some("deck2.play"));
    }

    #[test]
    fn switches_and_encoders_pressing_keys() {
        let profile = profile(
            r#"{ "name": "C", "controls": {
                 "range": { "cc": 5, "positions": { "0": "general.tempoRange", "127": "general.tempoRange.previous" } },
                 "browse": { "cc": 6, "encoding": "relative", "left": "library.previous", "right": "library.next" } } }"#,
        )
        .model()
        .unwrap();
        let targets: Vec<_> = profile
            .controls
            .iter()
            .map(|c| (c.target.as_str(), c.on_value, c.down.as_ref().map(TargetId::as_str)))
            .collect();
        assert_eq!(
            targets,
            [
                ("general.tempoRange", Some(0), None),
                ("general.tempoRange.previous", Some(127), None),
                ("library.next", None, Some("library.previous")),
            ]
        );
    }

    #[test]
    fn what_does_not_hold_together_is_told() {
        let problems = profile(
            r#"{ "name": "C", "sides": [{ "name": "left", "decks": [1] }],
                 "deck": { "play": { "note": 11, "do": "play" }, "jog": { "do": "jog" }, "mute": { "note": 3 },
                           "pick": { "note": 4, "do": "deck.2" } },
                 "pages": { "pads": { "cues": [] } } }"#,
        )
        .model()
        .unwrap_err();
        assert_eq!(
            problems,
            [
                "side left has no channel, and the decks none",
                "play: no channels deck",
                "jog: no channels deck",
                "mute: no channels deck",
                "pick: no channels deck",
                "pages of pads, which is no control",
            ]
        );
    }

    #[test]
    fn a_toggle_goes_back_to_the_first_page_and_a_side_keeps_its_page_over_its_decks() {
        let profile = profile(
            r#"{ "name": "C", "sides": [{ "name": "left", "decks": [1, 3], "channel": 0 }],
                 "deck": {
                   "pad": { "note": [0] },
                   "hot": { "note": 27, "do": "page.hot", "toggle": true },
                   "top": { "note": 40, "do": "deck.first" },
                   "bottom": { "note": 41, "do": "deck.second" }
                 },
                 "pages": { "pad": { "base": ["play"], "hot": ["hotcue1"] } } }"#,
        )
        .model()
        .unwrap();
        let driven = pressed(&profile, &[(0, 27), (0, 0), (0, 41), (0, 0), (0, 27), (0, 0)]);
        let group = "page-base-hot-left";
        let expected = [
            format!("mode.{group}.hot"),
            "deck1.hotcue1".to_owned(),
            "mode.deck-left.3".to_owned(),
            "deck3.hotcue1".to_owned(),
            format!("mode.{group}.base"),
            "deck3.play".to_owned(),
        ];
        assert_eq!(driven, expected);
        let lit = |c: &&ProfileLight| c.control == Control::note(0, 27);
        let shown: BTreeSet<&str> = profile.lights.iter().filter(lit).map(|l| l.target.as_str()).collect();
        assert_eq!(shown, BTreeSet::from([expected[0].as_str()]), "lit on its page, whichever shows");
    }

    #[test]
    fn a_key_held_by_name_gives_controls_another_action() {
        let profile = profile(
            r#"{ "name": "C", "channels": { "deck": [0] }, "sides": [{ "name": "left", "decks": [1] }],
                 "deck": {
                   "grid": { "note": 5, "do": "shift.grid" },
                   "nudge": { "note": 6, "do": "jump.forward", "while": { "grid": "grid.later" } }
                 } }"#,
        )
        .model()
        .unwrap();
        let mappings = Mappings::from(profile.mappings("C").collect::<Vec<Mapping>>());
        let mut reader = Reader::default();
        let mut read = |number, raw| {
            let event = Event { control: Control::note(0, number), raw };
            reader.read(&mappings, "C", event).map(|(m, _)| m.target.as_str().to_owned())
        };
        assert_eq!(read(6, 127).as_deref(), Some("deck1.jump.forward"));
        read(6, 0);
        read(5, 127);
        assert_eq!(read(6, 127).as_deref(), Some("deck1.grid.later"));
    }

    #[test]
    fn a_layout_gives_its_pages_to_the_controls_the_profile_has() {
        let profile = |layouts: &str, deck: &str| {
            let text = format!(
                r#"{{"name": "M", "channels": {{"deck": [0]}}, "sides": [{{"name": "left", "decks": [1]}}],
                "layouts": [{layouts}], "deck": {{{deck}}}}}"#
            );
            Profile::read(&text).unwrap().model()
        };
        let jump = r#""jump": {"note": [32, 33, 34, 35, 36, 37, 38, 39]}"#;
        let model = profile(r#""beatJump""#, jump).unwrap();
        assert_eq!(model.controls.len(), 24, "eight pads in three pages");
        assert_eq!(model.controls[0].target.as_str(), "deck1.jump.-1");
        assert_eq!(profile(r#""beatJumps""#, jump).unwrap_err(), ["no layout beatJumps"]);
        assert_eq!(profile(r#""keyShift""#, jump).unwrap_err(), ["layout keyShift is of no control"]);
    }

    #[test]
    fn every_action_of_the_layouts_is_known() {
        let actions = |entry: &Entry| match entry {
            Entry::Action(action) => vec![action.clone()],
            Entry::Key(key) => {
                key.action.iter().flat_map(|a| a.all().to_vec()).chain(key.shows.clone()).collect()
            }
        };
        for (name, layout) in layouts() {
            for entry in layout.values().flat_map(PageSets::sets).flat_map(|p| p.values().flatten().flatten())
            {
                for action in actions(entry) {
                    let known = action.starts_with("page.")
                        || TargetId::from(format!("deck1.{action}")).target().is_some();
                    assert!(known, "{name}: {action}");
                }
            }
        }
    }
}

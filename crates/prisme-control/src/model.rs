//! What the controllers run on: a model's profile read into its mappings, the modes its pages
//! and sides are, its lights, meters and rings. Code alone: no file is written in this form.

use crate::hid::{self, Field, HidDevice};
use crate::id::{SourceId, TargetId};
use crate::light::{LightValue, LightValues, OFF, ON};
use crate::mapping::{in_modes, Mapping, Modes, ProfileControl, When};
use crate::message::Control;
use crate::target::{DeckAction, Target};
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};

/// The version of the profile format, raised when profiles may use what an older Prisme does
/// not read: a profile published after it was raised is left to the Prisme that reads it.
pub const PROFILE_FORMAT: u32 = 6;

/// Steps in a turn of a jog wheel whose model does not tell. Most controllers send
/// hundreds; the number only scales scratches and nudges.
pub const JOG_STEPS_PER_TURN: f64 = 720.0;

/// What Prisme knows of a controller model before anything is learnt on it, read from its
/// profile: the controls it maps, the lights beyond those controls' own, what it shows.
#[derive(Debug, Clone, PartialEq)]
pub struct Model {
    /// The model, as the settings show it.
    pub name: String,
    /// The controller is the MIDI port whose name holds one of these (case aside); of
    /// several models, the one whose name is the longest (a DDJ-SB2 is no DDJ-SB). None for a
    /// HID controller.
    pub ports: Vec<String>,
    /// A HID controller: how it is found, and its output reports. Its controls and lights are
    /// fields of its reports.
    pub hid: Option<HidDevice>,
    /// The code that speaks to it beyond its notes and controllers (see [`crate::driver`]).
    pub driver: Option<String>,
    /// Steps in a turn of its jog wheels, measured on the controller.
    pub jog_steps_per_turn: f64,
    /// Where the mapping comes from, when it is not Prisme's own.
    pub credits: String,
    /// Tried on the controller itself, not only read from another program's mapping.
    pub verified: bool,
    /// Another profile for the ports of a model (a firmware or an edition of its own): never
    /// found by itself, offered in the settings for a controller its ports fit.
    pub variant: bool,
    /// Its groups of controls in a mode each: a side's deck, a set of pages.
    pub modes: Vec<ModeGroup>,
    pub controls: Vec<ProfileControl>,
    pub lights: Vec<ProfileLight>,
    pub meters: Vec<Meter>,
    /// Values shown on the controller: a ring around a jog wheel, a knob's ring of lights.
    pub outputs: Vec<Output>,
}

/// A value shown on `control`: `source`'s position from 0 to 1 (`deck1.position` of its
/// track, `deck1.turn` of its record at 33⅓, or a fader's: `deck1.fx.mix`), from `min` to
/// `max`; nothing to show (no track, a stem not separated…), 0 if `min` and `max` are above
/// it, else `min`.
#[derive(Debug, Clone, PartialEq)]
pub struct Output {
    pub source: SourceId,
    pub control: Control,
    pub min: u8,
    pub max: u8,
    /// While each group named is in its mode only.
    pub when: Vec<When>,
}

impl Output {
    /// The value showing `position` (0 to 1).
    pub fn value(&self, position: f32) -> u8 {
        let span = f32::from(self.max) - f32::from(self.min);
        (f32::from(self.min) + position.clamp(0.0, 1.0) * span).round() as u8
    }

    /// The value showing nothing: 0 below values from 1 up, which the controllers keep dark
    /// there (a ring of 1 to 15 lights its first LED at 1, none at 0), else the start of its
    /// travel.
    pub fn off(&self) -> u8 {
        if self.min.min(self.max) > 0 {
            0
        } else {
            self.min
        }
    }

    /// Whether it shows in `modes`.
    pub fn shown_in(&self, modes: &Modes) -> bool {
        in_modes(&self.when, modes)
    }
}

/// A group of controls and its modes, the first one to begin with.
#[derive(Debug, Clone, PartialEq)]
pub struct ModeGroup {
    pub group: String,
    pub modes: Vec<String>,
}

/// A level shown on the controller: `source`'s (`deck1`…, `main`, `main.left`,
/// `main.right`), on the scale of Mixxx's meters or raised to `curve` (1 straight), by the
/// value of one control or on LEDs.
#[derive(Debug, Clone, PartialEq)]
pub struct Meter {
    pub source: String,
    pub on: MeterOn,
    pub curve: f32,
    /// On the scale of Mixxx's meters (see [`meter_scale`]), in place of `curve`.
    pub vu: bool,
    /// While each group named is in its mode only.
    pub when: Vec<When>,
}

/// A level on the scale of the meters of most controllers' own scripts (Mixxx's): the level
/// of the moment, 0 to 1, as its decibels are spread over the meter.
pub fn meter_scale(level: f32) -> f32 {
    (9.0 * level.clamp(0.0, 1.0) + 1.0).log10()
}

/// Where a meter shows its level.
#[derive(Debug, Clone, PartialEq)]
pub enum MeterOn {
    /// On `control`, from `min` to `max`, or as one of `steps` (the values at silence, then
    /// at each equal share of the level); `clip` for a while after the level reached full
    /// scale.
    Control { control: Control, min: u8, max: u8, steps: Vec<u8>, clip: Option<u8> },
    /// On LEDs switched one by one, each lit from its own share of the level.
    Leds { leds: Vec<MeterLed> },
}

/// An LED of a meter, lit once the level reaches `from`: its values `on` and `off`, as a
/// light's, and `clip` if it shows another for a while after the level reached full scale.
#[derive(Debug, Clone, PartialEq)]
pub struct MeterLed {
    pub control: Control,
    pub from: f32,
    pub values: LightValues,
}

/// The state of an LED of a meter for a while after the level reached full scale.
const CLIP: &str = "clip";

impl Meter {
    /// Whether it shows in `modes`.
    pub fn shown_in(&self, modes: &Modes) -> bool {
        in_modes(&self.when, modes)
    }

    /// What its controls show at `level` (full scale 1), `clipping` for a while after the
    /// level reached full scale: each given to `show`, in turn.
    pub fn show(&self, level: f32, clipping: bool, mut show: impl FnMut(Control, &LightValue)) {
        let shaped = if self.vu { meter_scale(level) } else { level.clamp(0.0, 1.0).powf(self.curve) };
        match &self.on {
            MeterOn::Control { control, clip: Some(clip), .. } if clipping => {
                show(*control, &LightValue::Steady(*clip))
            }
            MeterOn::Control { control, min, max, steps, .. } => {
                let value = match steps.len().checked_sub(1) {
                    Some(last) => steps[(shaped * last as f32).round() as usize],
                    None => (f32::from(*min) + shaped * (f32::from(*max) - f32::from(*min))).round() as u8,
                };
                show(*control, &LightValue::Steady(value))
            }
            MeterOn::Leds { leds } => {
                leds.iter().for_each(|led| show(led.control, &led.value(shaped, clipping)))
            }
        }
    }
}

impl MeterLed {
    /// Its value at `shaped`, the level past its meter's curve.
    fn value(&self, shaped: f32, clipping: bool) -> Cow<'_, LightValue> {
        let state = if clipping && self.values.has(CLIP) {
            CLIP
        } else if shaped >= self.from {
            ON
        } else {
            OFF
        };
        self.values.value(state)
    }
}

/// A light that is not the control of its action: its values by state.
#[derive(Debug, Clone, PartialEq)]
pub struct ProfileLight {
    pub target: TargetId,
    pub control: Control,
    /// While each group named is in its mode only.
    pub when: Vec<When>,
    /// Its values by the colour of its action, the nearest colour's (see the controls').
    pub palette: BTreeMap<String, u8>,
    pub values: LightValues,
}

impl ProfileLight {
    /// Its value in `state`, while its group is in `modes`.
    pub fn value(&self, state: &str, modes: &Modes) -> Option<Cow<'_, LightValue>> {
        in_modes(&self.when, modes).then(|| self.values.value(state))
    }
}

impl Model {
    /// How closely the port `port` is this model: the length of the longest of its names the
    /// port holds, case aside; `None` if it holds none. A HID device is the model of its ids.
    pub fn fits(&self, port: &str) -> Option<usize> {
        self.fit(&port.to_lowercase())
    }

    /// [`Model::fits`], `port` in lower case.
    fn fit(&self, port: &str) -> Option<usize> {
        match (hid::ids_of(port), &self.hid) {
            (Some(ids), Some(device)) => return (ids == (device.vendor_id, device.product_id)).then_some(1),
            (Some(_), None) | (None, Some(_)) => return None,
            (None, None) => {}
        }
        self.ports
            .iter()
            .map(|p| p.to_lowercase())
            .filter(|p| port.contains(p.as_str()))
            .map(|p| p.len())
            .max()
    }

    /// Whether the model has no mixer of its own: its channel faders or its crossfader are
    /// messages for the software to mix by (a DDJ-SB2's), not the sound card's own mix.
    pub fn mixes_in_software(&self) -> bool {
        self.controls.iter().any(|c| {
            let target = c.target.as_str();
            target == "mixer.crossfader"
                || target
                    .strip_prefix("deck")
                    .and_then(|rest| rest.split_once('.'))
                    .is_some_and(|(deck, action)| action == "volume" && deck.parse::<u8>().is_ok())
        })
    }

    /// The decks its controls drive, by their place (0 for deck A).
    pub fn decks(&self) -> BTreeSet<usize> {
        let deck = |c: &ProfileControl| match c.target.target()? {
            Target::Deck(deck, _) => Some(*deck),
            _ => None,
        };
        self.controls.iter().filter_map(deck).collect()
    }

    /// Whether some of its controls are of no deck: a crossfader, a browser, but not a shift or a
    /// mode alone, which are for its other controls.
    pub fn has_more_than_decks(&self) -> bool {
        self.controls.iter().filter_map(|c| c.target.target()).any(|target| {
            target.deck().is_none() && !matches!(target, Target::Shift(_) | Target::Mode { .. })
        })
    }

    /// Whether it has a deck either side of its mixer, a jog wheel on each: decks A and C are on
    /// its left, B and D on its right.
    pub fn has_two_sides(&self) -> bool {
        let wheel = |side: usize| {
            self.controls.iter().any(|c| {
                matches!(c.target.target(), Some(Target::Deck(deck, DeckAction::Jog)) if deck % 2 == side)
            })
        };
        self.mixes_in_software() && wheel(0) && wheel(1)
    }

    /// The mappings of this model on `device`.
    pub fn mappings<'m>(&'m self, device: &'m str) -> impl Iterator<Item = Mapping> + 'm {
        self.controls.iter().map(move |c| Mapping::new(device, c.clone()))
    }

    /// The modes its groups begin in.
    pub fn first_modes(&self) -> Modes {
        self.modes.iter().filter_map(|g| Some((g.group.clone(), g.modes.first()?.clone()))).collect()
    }

    /// The controls it reads: those it maps and the keys of its chords.
    fn inputs(&self) -> impl Iterator<Item = Control> + '_ {
        self.controls.iter().flat_map(|c| std::iter::once(c.control).chain(c.chord.as_ref().map(|c| c.with)))
    }

    /// The fields of a HID controller's reports it reads.
    pub fn hid_inputs(&self) -> BTreeSet<Field> {
        self.inputs().filter_map(|c| if let Control::Hid(field) = c { Some(field) } else { None }).collect()
    }

    /// The lights and outputs it shows things on, but its keys' own.
    fn shown_on(&self) -> impl Iterator<Item = Control> + '_ {
        let meters = self.meters.iter().flat_map(|m| match &m.on {
            MeterOn::Control { control, .. } => vec![*control],
            MeterOn::Leds { leds } => leds.iter().map(|l| l.control).collect(),
        });
        let lights = self.lights.iter().map(|l| l.control);
        lights.chain(meters).chain(self.outputs.iter().map(|o| o.control))
    }

    /// What does not hold together in it: an action alone of a control that is no shift key, a
    /// MIDI control of a HID model or the other way round, a HID light beyond its output
    /// reports, an input report asked that no control reads.
    pub fn problems(&self) -> Vec<String> {
        let shift = |c: &ProfileControl| matches!(c.target.target(), Some(Target::Shift(_)));
        let mut problems: Vec<String> = self
            .controls
            .iter()
            .filter(|c| c.alone.is_some() && !shift(c))
            .map(|c| format!("{} has an action alone, though it is no shift", c.control))
            .collect();
        let Some(device) = &self.hid else {
            if self.inputs().chain(self.shown_on()).any(|c| matches!(c, Control::Hid(_))) {
                problems.push("a HID control in a model of no HID device".to_owned());
            }
            return problems;
        };
        let lit = device.leds.iter().map(|l| l.led);
        for control in self.inputs().chain(device.leds.iter().map(|l| l.control)) {
            if !matches!(control, Control::Hid(_)) {
                problems.push(format!("{control} is not a field of a HID report"));
            }
        }
        for control in self.shown_on().chain(lit) {
            let report = match control {
                Control::Hid(led) => device.outputs.iter().find(|o| o.report == led.report).map(|o| (o, led)),
                _ => None,
            };
            if report.is_none_or(|(report, led)| led.span().end > usize::from(report.length)) {
                problems.push(format!("{control} is not a light of an output report"));
            }
        }
        let read: BTreeSet<u8> = self.hid_inputs().iter().map(|f| f.report).collect();
        for id in device.inputs.iter().filter(|id| !read.contains(id)) {
            problems.push(format!("input report {id} asked, though no control is a field of it"));
        }
        problems
    }
}

#[cfg(test)]
pub(crate) mod testing {
    use super::*;

    pub fn model(name: &str, ports: &[&str], controls: &[(Control, &str)]) -> Model {
        Model {
            name: name.into(),
            ports: ports.iter().map(|&p| p.into()).collect(),
            hid: None,
            driver: None,
            jog_steps_per_turn: JOG_STEPS_PER_TURN,
            credits: String::new(),
            verified: false,
            variant: false,
            modes: Vec::new(),
            controls: controls
                .iter()
                .map(|&(control, target)| ProfileControl {
                    control,
                    target: target.into(),
                    ..Default::default()
                })
                .collect(),
            lights: Vec::new(),
            meters: Vec::new(),
            outputs: Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::testing::model;
    use super::*;
    use crate::hid::{Led, OutputReport};

    fn sb2() -> Model {
        model("Pioneer DDJ-SB2", &["DDJ-SB2"], &[(Control::note(0, 11), "deck1.play")])
    }

    #[test]
    fn a_model_whose_faders_are_messages_mixes_in_software() {
        let with = |target| model("X", &[], &[(Control::control_change(0, 19), target)]);
        assert!(with("deck2.volume").mixes_in_software());
        assert!(with("mixer.crossfader").mixes_in_software());
        assert!(!with("deck1.play").mixes_in_software());
        assert!(!with("deck1.sampler.volume").mixes_in_software());
    }

    #[test]
    fn a_shift_or_a_mode_is_of_the_decks_it_serves() {
        let with = |targets: &[&str]| {
            let keys: Vec<_> = (0..).zip(targets).map(|(n, target)| (Control::note(0, n), *target)).collect();
            model("X", &[], &keys)
        };
        assert!(!with(&["deck1.play", "shift", "mode.pads.roll", "library.load2"]).has_more_than_decks());
        assert!(with(&["deck1.play", "mixer.crossfader"]).has_more_than_decks());
    }

    #[test]
    fn a_model_has_two_sides_with_a_wheel_on_each_and_a_mixer_between_them() {
        let with = |targets: &[&str]| {
            let control = |(n, &target)| (Control::control_change(0, n as u8), target);
            model("X", &[], &targets.iter().enumerate().map(control).collect::<Vec<_>>())
        };
        let four = with(&["deck1.jog", "deck2.jog", "deck3.jog", "mixer.crossfader", "library.load4"]);
        assert!(four.has_two_sides());
        assert_eq!(Vec::from_iter(four.decks()), [0, 1, 2], "a track loaded is none it drives");
        assert!(!with(&["deck1.jog", "deck2.jog"]).has_two_sides(), "two players");
        assert!(!with(&["deck1.jog", "deck1.volume"]).has_two_sides());
        assert!(!with(&["deck1.volume", "deck2.volume"]).has_two_sides());
    }

    #[test]
    fn a_model_fits_its_ports_on_every_system() {
        let model = sb2();
        assert!(model.fits("DDJ-SB2").is_some());
        assert!(model.fits("PIONEER DDJ-SB2:PIONEER DDJ-SB2 MIDI 1 24:0").is_some());
        assert!(model.fits("2- ddj-sb2").is_some());
        assert_eq!(model.fits("DDJ-SB3"), None);
    }

    #[test]
    fn the_longest_name_a_port_holds_tells_its_model() {
        let older = Model { name: "Pioneer DDJ-SB".into(), ports: vec!["DDJ-SB".into()], ..sb2() };
        assert!(sb2().fits("PIONEER DDJ-SB2") > older.fits("PIONEER DDJ-SB2"));
        assert_eq!(sb2().fits("PIONEER DDJ-SB"), None);
        assert!(older.fits("PIONEER DDJ-SB").is_some());
    }

    fn hid_device(outputs: Vec<OutputReport>, leds: Vec<Led>) -> HidDevice {
        HidDevice {
            vendor_id: 0x17cc,
            product_id: 0x1310,
            interface: None,
            usage_page: None,
            usage: None,
            inputs: Vec::new(),
            outputs,
            rewrite: false,
            leds,
            brightness: 127,
        }
    }

    fn field(report: u8, byte: u16, bits: u8) -> Control {
        Control::Hid(Field { report, byte, bit: 0, bits, big_endian: false })
    }

    #[test]
    fn a_hid_controller_is_the_model_of_its_ids_and_no_port_names_it() {
        let s4 = Model {
            hid: Some(hid_device(Vec::new(), Vec::new())),
            ..model("Traktor Kontrol S4 MK2", &[], &[(field(1, 13, 1), "deck1.play")])
        };
        let s2 = Model { name: "S2".into(), ports: vec!["S4".into()], hid: None, ..s4.clone() };
        let plugged = hid::device_name("Traktor Kontrol S4 MK2", 0x17cc, 0x1310);
        assert!(s4.fits(&plugged) > s2.fits(&plugged));
        assert_eq!(s4.fits("Kontrol S4 MIDI"), None, "a HID model names no port");
        assert!(s2.fits("Kontrol S4 MIDI").is_some());
        assert_eq!(s4.fits("Traktor Kontrol S4 (HID 17cc:1111)"), None, "a MIDI model no HID device");
    }

    #[test]
    fn a_hid_model_holds_together() {
        let outputs = vec![OutputReport { report: 128, length: 4, bytes: BTreeMap::new() }];
        let leds = vec![Led { control: field(1, 1, 1), led: field(128, 1, 8) }];
        let with_light = |control| Model {
            hid: Some(hid_device(outputs.clone(), leds.clone())),
            lights: vec![ProfileLight {
                target: "deck1.sync".into(),
                control,
                when: Vec::new(),
                palette: BTreeMap::new(),
                values: LightValues::default(),
            }],
            ..model("S4", &[], &[(field(1, 1, 1), "deck1.play")])
        };
        assert_eq!(with_light(field(128, 1, 24)).problems(), Vec::<String>::new());
        assert_eq!(
            with_light(field(128, 2, 24)).problems(),
            ["report 128, byte 2, 24 bits is not a light of an output report"]
        );
        assert_eq!(
            with_light(Control::note(0, 1)).problems(),
            ["note 1, channel 1 is not a light of an output report"]
        );
        let mut m = with_light(field(128, 1, 8));
        m.hid.as_mut().unwrap().inputs = vec![1, 2];
        assert_eq!(m.problems(), ["input report 2 asked, though no control is a field of it"]);
        m.hid = None;
        assert_eq!(m.problems(), ["a HID control in a model of no HID device"]);
        assert_eq!(m.hid_inputs().len(), 1);
    }

    #[test]
    fn only_a_shift_key_has_an_action_alone() {
        let mut m =
            model("C", &[], &[(Control::note(0, 1), "shift.erase"), (Control::note(0, 2), "deck1.play")]);
        m.controls[0].alone = Some("general.close".into());
        assert!(m.problems().is_empty());
        m.controls[1].alone = Some("general.close".into());
        assert_eq!(m.problems(), ["note 2, channel 1 has an action alone, though it is no shift"]);
    }

    fn on_control(min: u8, max: u8, steps: &[u8], clip: Option<u8>) -> Meter {
        Meter {
            source: "deck1".into(),
            on: MeterOn::Control {
                control: Control::control_change(0, 2),
                min,
                max,
                steps: steps.to_vec(),
                clip,
            },
            curve: 1.0,
            vu: false,
            when: Vec::new(),
        }
    }

    /// What `meter` shows at `level`, `clipping` or not.
    fn shown(meter: &Meter, level: f32, clipping: bool) -> Vec<(Control, LightValue)> {
        let mut shown = Vec::new();
        meter.show(level, clipping, |control, value| shown.push((control, value.clone())));
        shown
    }

    /// The value a meter on one control shows at `level`.
    fn value(meter: &Meter, level: f32) -> u8 {
        match shown(meter, level, false)[..] {
            [(_, LightValue::Steady(value))] => value,
            ref shown => panic!("not a value on one control: {shown:?}"),
        }
    }

    #[test]
    fn a_meter_follows_its_curve_or_the_meters_scale() {
        let curved = Meter { curve: 2.5, ..on_control(0, 127, &[], None) };
        assert_eq!([1.0, 0.5, 2.0].map(|l| value(&curved, l)), [127, 22, 127]);
        let vu = Meter { vu: true, ..on_control(0, 100, &[], None) };
        // a level of 0.5 on the meters' scale
        assert_eq!(value(&vu, (10f32.powf(0.5) - 1.0) / 9.0), 50);
    }

    #[test]
    fn a_meter_starts_at_its_least_value_or_shows_steps() {
        let offset = on_control(48, 63, &[], None);
        assert_eq!((value(&offset, 0.0), value(&offset, 1.0)), (48, 63));
        let stepped = on_control(0, 127, &[0, 1, 21, 41, 61, 81], None);
        assert_eq!([0.0, 0.2, 0.5, 1.0].map(|l| value(&stepped, l)), [0, 1, 41, 81]);
    }

    #[test]
    fn a_meter_shows_its_clip_value_while_clipping() {
        let meter = on_control(0, 117, &[], Some(119));
        assert_eq!(shown(&meter, 0.5, true), [(Control::control_change(0, 2), LightValue::Steady(119))]);
    }

    fn leds() -> Meter {
        let led = |number, from, values: &[(&str, LightValue)]| MeterLed {
            control: Control::control_change(0, number),
            from,
            values: values.iter().map(|(state, value)| ((*state).to_owned(), value.clone())).collect(),
        };
        let steady = LightValue::Steady;
        Meter {
            on: MeterOn::Leds {
                leds: vec![
                    led(83, 0.2, &[]),
                    led(84, 0.6, &[("on", steady(6)), ("off", steady(1))]),
                    led(85, 0.9, &[("on", steady(9)), ("off", steady(0)), ("clip", steady(127))]),
                ],
            },
            ..on_control(0, 127, &[], None)
        }
    }

    fn lit(meter: &Meter, level: f32, clipping: bool) -> Vec<LightValue> {
        shown(meter, level, clipping).into_iter().map(|(_, value)| value).collect()
    }

    #[test]
    fn each_led_of_a_meter_lights_from_its_own_share_with_a_lights_values() {
        let meter = leds();
        let steady = LightValue::Steady;
        assert_eq!(lit(&meter, 0.0, false), [steady(0), steady(1), steady(0)]);
        assert_eq!(lit(&meter, 0.2, false), [steady(127), steady(1), steady(0)]);
        assert_eq!(lit(&meter, 0.9, false), [steady(127), steady(6), steady(9)]);
        assert_eq!(lit(&meter, 3.0, false), [steady(127), steady(6), steady(9)]);
        assert_eq!(
            lit(&meter, 0.5, true),
            [steady(127), steady(1), steady(127)],
            "the others show the level"
        );
    }

    #[test]
    fn an_output_spans_its_values_and_shows_nothing_dark_below_them() {
        let output = |min, max| Output {
            source: "deck1.position".into(),
            control: Control::control_change(0, 6),
            min,
            max,
            when: Vec::new(),
        };
        assert_eq!([0.0, 0.5, 1.0].map(|p| output(1, 21).value(p)), [1, 11, 21]);
        assert_eq!(output(1, 15).off(), 0, "a ring of 15 LEDs");
        assert_eq!(output(29, 21).off(), 0, "upside down");
        assert_eq!(output(0, 127).off(), 0);
        assert_eq!(output(127, 0).off(), 127, "upside down from 0");
    }
}

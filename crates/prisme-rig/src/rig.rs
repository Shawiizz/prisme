//! The rig as the DJ keeps it: the cables, and what was chosen of each device.

use crate::device::{Device, DeviceKey, Known, Setup};
use crate::ports::{Cable, ControlPart, Refusal, Sink, Source};
use crate::usual::Met;
use prisme_audio_io::Backend;
use prisme_control::{Plays, Wires};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// How many devices are remembered, those with a cable aside.
const KNOWN_KEPT: usize = 16;

/// Where a node of the schematic was put.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(rename = "NodePosition"))]
pub struct Position {
    pub x: f32,
    pub y: f32,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(rename = "RigState"))]
pub struct Rig {
    pub cables: Vec<Cable>,
    /// What was chosen of each device: its driver, its period.
    pub setups: BTreeMap<DeviceKey, Setup>,
    /// The devices met, the last first.
    pub known: Vec<Known>,
    /// The controllers met, whose usual cables are not laid by themselves again.
    pub met: Met,
    /// The simulated record is on the schematic, cabled or not.
    pub simulated: bool,
    /// Where the nodes of the schematic are, by name.
    pub layout: BTreeMap<String, Position>,
}

impl Rig {
    /// Joins `from` to `to`, with `decks` decks, beside the cables there are.
    pub fn connect(&mut self, from: Source, to: Sink, decks: usize) -> Result<(), Refusal> {
        let cable = Cable { from, to };
        cable.check(decks)?;
        if !self.cables.contains(&cable) {
            self.cables.push(cable);
        }
        Ok(())
    }

    /// Cuts the cable from `from` to `to`.
    pub fn disconnect(&mut self, from: &Source, to: &Sink) {
        self.cables.retain(|c| c.from != *from || c.to != *to);
    }

    /// Cuts `cables`, those there are.
    pub fn cut(&mut self, cables: &[Cable]) {
        self.cables.retain(|c| !cables.contains(c));
    }

    /// Whether a cable goes to `device` or comes from it, or from the controller that comes with it.
    pub fn uses(&self, device: &Known) -> bool {
        self.sounds(&device.key) || device.controller.as_ref().is_some_and(|c| self.drives(&c.key))
    }

    /// Whether a cable goes to the sound of `device` or comes from it.
    pub(crate) fn sounds(&self, device: &DeviceKey) -> bool {
        self.cables.iter().any(|c| c.joins(device))
    }

    /// Whether a cable comes from `controller`.
    pub(crate) fn drives(&self, controller: &DeviceKey) -> bool {
        self.cables.iter().any(|c| c.controller() == Some(controller))
    }

    /// What `controller` drives of `decks` decks.
    pub fn wires_of(&self, controller: &DeviceKey, decks: usize) -> Wires {
        let own = || self.cables.iter().filter(|c| c.controller() == Some(controller) && c.is_valid(decks));
        let driven = own().filter_map(|cable| match (&cable.from, &cable.to) {
            (Source::Control { part: ControlPart::Deck { deck: own }, .. }, Sink::Deck { deck }) => {
                Some((usize::from(*own), usize::from(*deck)))
            }
            _ => None,
        });
        let mixer = own().any(|cable| cable.to == Sink::Mixer);
        let mut wires = Wires::new(driven, mixer);
        wires.plays = self.plays_on(controller);
        wires
    }

    /// What plays on the sound card of `controller`.
    fn plays_on(&self, controller: &DeviceKey) -> Plays {
        let of = |known: &&Known| known.controller.as_ref().is_some_and(|c| c.key == *controller);
        let Some(card) = self.known.iter().find(of).map(|known| &known.key) else { return Plays::default() };
        let plays = |source: Source| {
            let there = |to: &Sink| matches!(to, Sink::Output { device, .. } if device == card);
            self.cables.iter().any(|c| c.from == source && there(&c.to))
        };
        Plays { master: plays(Source::Master), headphones: plays(Source::Headphones) }
    }

    /// Whether the DJ's own mixer mixes: decks are on outputs of their own, and neither the master
    /// nor the booth is on any.
    pub fn mixed_outside(&self, decks: usize) -> bool {
        let played = |of: fn(&Source) -> bool| {
            let out = |c: &&Cable| matches!(c.to, Sink::Output { .. }) && c.is_valid(decks);
            self.cables.iter().filter(out).any(|c| of(&c.from))
        };
        played(|from| matches!(from, Source::Deck { .. }))
            && !played(|from| matches!(from, Source::Master | Source::Booth))
    }

    /// Whether something drives Prisme's mixer: with the DJ's own, all of it but its faders then acts
    /// on the decks.
    pub fn mixer_driven(&self, decks: usize) -> bool {
        self.cables.iter().any(|c| c.to == Sink::Mixer && c.is_valid(decks))
    }

    pub fn setup_of(&self, device: &DeviceKey) -> Setup {
        self.setups.get(device).copied().unwrap_or_default()
    }

    pub fn set_driver(&mut self, device: &DeviceKey, driver: Option<Backend>) {
        self.set_up(device, |setup| setup.driver = driver);
    }

    pub fn set_buffer(&mut self, device: &DeviceKey, frames: Option<u32>) {
        self.set_up(device, |setup| setup.buffer_frames = frames);
    }

    fn set_up(&mut self, device: &DeviceKey, change: impl FnOnce(&mut Setup)) {
        let mut setup = self.setup_of(device);
        change(&mut setup);
        if setup == Setup::default() {
            self.setups.remove(device);
        } else {
            self.setups.insert(device.clone(), setup);
        }
    }

    /// Forgets `device`: its cables, its setup and its name, as if it had never been plugged in.
    pub fn forget(&mut self, device: &DeviceKey) {
        let known = self.known.iter().find(|k| k.key == *device);
        let controller = known.and_then(|k| k.controller.as_ref()).map(|c| c.key.clone());
        self.cables
            .retain(|c| !c.joins(device) && (controller.is_none() || c.controller() != controller.as_ref()));
        self.met.forget(device);
        if let Some(controller) = &controller {
            self.met.forget(controller);
        }
        self.setups.remove(device);
        self.known.retain(|k| k.key != *device);
    }

    /// Remembers the devices plugged in now, the last met first.
    pub fn observe(&mut self, devices: &[Device]) {
        for device in devices.iter().rev() {
            self.know(device.known());
        }
        let mut kept = 0;
        let mut known = std::mem::take(&mut self.known);
        known.retain(|k| {
            kept += 1;
            kept <= KNOWN_KEPT || self.uses(k)
        });
        self.known = known;
    }

    /// Remembers a device, as the last met.
    pub fn know(&mut self, device: Known) {
        self.known.retain(|k| k.key != device.key);
        self.known.insert(0, device);
    }

    /// The devices with a cable that are not among `devices`. The controller of one that is there
    /// under another name (without its card) goes with that one.
    pub fn away(&self, devices: &[Device]) -> Vec<Known> {
        let controllers = || devices.iter().filter_map(|d| d.controller.as_ref()).map(|c| &c.key);
        let known = self.known.iter().filter(|k| devices.iter().all(|d| d.key != k.key)).cloned();
        let alone = known.map(|mut known| {
            known.controller = known.controller.filter(|c| controllers().all(|there| *there != c.key));
            known
        });
        alone.filter(|known| self.uses(known)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device::testing::{card, controller};
    use crate::ports::Span;

    fn out(device: &str, pair: u16) -> Sink {
        Sink::Output { device: DeviceKey::new(device), span: Span::pair(pair) }
    }

    fn input(device: &str, pair: u16) -> Source {
        Source::Input { device: DeviceKey::new(device), span: Span::pair(pair) }
    }

    fn deck_of(name: &str, deck: u8) -> Source {
        Source::Control { controller: DeviceKey::new(name), part: ControlPart::Deck { deck } }
    }

    fn mixer_of(name: &str) -> Source {
        Source::Control { controller: DeviceKey::new(name), part: ControlPart::Mixer }
    }

    fn rig(cables: impl IntoIterator<Item = (Source, Sink)>) -> Rig {
        let mut rig = Rig::default();
        for (from, to) in cables {
            rig.connect(from, to, 4).unwrap();
        }
        rig
    }

    #[test]
    fn a_rig_kept_is_read_again() {
        let mut rig = rig([(Source::Master, out("flx4", 0)), (deck_of("flx4", 0), Sink::Deck { deck: 0 })]);
        rig.observe(&[controller("flx4", 4), card("umc", 4, 4)]);
        rig.set_driver(&DeviceKey::new("flx4"), Some(Backend::Asio));
        rig.cable_those_met(&[controller("flx4", 4)], 2);
        let kept = serde_json::to_string(&rig).unwrap();
        assert_eq!(serde_json::from_str::<Rig>(&kept).unwrap(), rig);
    }

    #[test]
    fn a_cable_takes_the_place_of_no_other() {
        let mut rig = rig([(input("umc", 0), Sink::Deck { deck: 0 }), (input("umc", 0), Sink::Mic)]);
        rig.connect(input("umc", 1), Sink::Deck { deck: 0 }, 2).unwrap();
        rig.connect(input("umc", 1), Sink::Mic, 2).unwrap();
        assert_eq!(rig.cables.len(), 4);
    }

    #[test]
    fn a_source_plays_on_as_many_outputs_as_there_are_cables() {
        let mut rig = rig([
            (Source::Master, out("a", 0)),
            (Source::Master, out("b", 0)),
            (Source::Headphones, out("a", 0)),
        ]);
        rig.connect(Source::Master, out("a", 0), 2).unwrap();
        assert_eq!(rig.cables.len(), 3, "the same cable twice is one");
        rig.disconnect(&Source::Master, &out("a", 0));
        assert_eq!(rig.cables.len(), 2);
    }

    #[test]
    fn a_deck_of_a_controller_drives_several_and_a_deck_is_driven_by_several() {
        let mut rig = rig([
            (input("umc", 0), Sink::Deck { deck: 0 }),
            (deck_of("flx4", 0), Sink::Deck { deck: 0 }),
            (deck_of("sb2", 1), Sink::Deck { deck: 0 }),
            (mixer_of("flx4"), Sink::Mixer),
            (mixer_of("sb2"), Sink::Mixer),
        ]);
        assert_eq!(rig.cables.len(), 5, "beside the sound that comes in");
        rig.connect(deck_of("flx4", 0), Sink::Deck { deck: 2 }, 4).unwrap();
        assert_eq!(rig.cables.len(), 6, "beside the one it had");
        let wires = |name: &str, decks| rig.wires_of(&DeviceKey::new(name), decks);
        assert_eq!(wires("flx4", 4), Wires::new([(0, 0), (0, 2)], true));
        assert_eq!(wires("flx4", 2), Wires::new([(0, 0)], true), "deck C is not in use");
        assert_eq!(wires("sb2", 4), Wires::new([(1, 0)], true));
        assert_eq!(wires("dv1", 4), Wires::default());
    }

    #[test]
    fn a_controller_is_told_what_plays_on_its_own_card() {
        let mut rig = rig([
            (mixer_of("flx4"), Sink::Mixer),
            (Source::Master, out("speakers", 0)),
            (Source::Headphones, out("flx4", 2)),
        ]);
        rig.observe(&[controller("flx4", 4), card("speakers", 0, 2)]);
        let plays = |rig: &Rig| rig.wires_of(&DeviceKey::new("flx4"), 2).plays;
        assert_eq!(plays(&rig), Plays { master: false, headphones: true });
        rig.connect(Source::Master, out("flx4", 0), 2).unwrap();
        assert_eq!(plays(&rig), Plays { master: true, headphones: true });
    }

    #[test]
    fn a_cable_that_cannot_be_is_refused_and_leaves_the_rig_alone() {
        let mut rig = Rig::default();
        assert_eq!(rig.connect(Source::Master, Sink::Mic, 2), Err(Refusal::Incompatible));
        assert_eq!(rig.connect(Source::Deck { deck: 2 }, out("a", 0), 2), Err(Refusal::NoDeck));
        assert!(rig.cables.is_empty());
    }

    #[test]
    fn the_djs_mixer_mixes_while_decks_only_are_cabled_to_outputs() {
        let decks = || [(Source::Deck { deck: 0 }, out("umc", 0)), (Source::Deck { deck: 1 }, out("umc", 1))];
        assert!(!Rig::default().mixed_outside(2));
        assert!(rig(decks()).mixed_outside(2));
        assert!(rig(decks().into_iter().chain([(Source::Headphones, out("umc", 2))])).mixed_outside(2));
        assert!(!rig(decks().into_iter().chain([(Source::Master, out("umc", 0))])).mixed_outside(2));
        assert!(!rig([(Source::Deck { deck: 2 }, out("umc", 0))]).mixed_outside(2), "deck C is not in use");
    }

    #[test]
    fn prismes_mixer_is_driven_by_the_mixer_part_of_a_controller_alone() {
        let mixer = Source::Control { controller: DeviceKey::new("flx4"), part: ControlPart::Mixer };
        assert!(!rig([(deck_of("flx4", 0), Sink::Deck { deck: 0 })]).mixer_driven(2));
        assert!(rig([(mixer, Sink::Mixer)]).mixer_driven(2));
    }

    #[test]
    fn a_device_forgotten_takes_its_cables_its_setup_and_its_name() {
        let mut rig = rig([
            (Source::Master, out("flx4", 0)),
            (deck_of("flx4", 0), Sink::Deck { deck: 0 }),
            (Source::Master, out("b", 0)),
        ]);
        rig.observe(&[controller("flx4", 4), card("b", 2, 0)]);
        let key = DeviceKey::new("flx4");
        rig.set_driver(&key, Some(Backend::Asio));
        rig.forget(&key);
        assert_eq!(rig.cables, [Cable { from: Source::Master, to: out("b", 0) }]);
        assert!(rig.setups.is_empty());
        assert_eq!(rig.known.iter().map(|k| k.key.as_str()).collect::<Vec<_>>(), ["b"]);
    }

    #[test]
    fn a_setup_as_it_comes_is_not_kept() {
        let mut rig = Rig::default();
        let key = DeviceKey::new("a");
        rig.set_buffer(&key, Some(128));
        assert_eq!(rig.setup_of(&key).buffer_frames, Some(128));
        rig.set_buffer(&key, None);
        assert!(rig.setups.is_empty());
    }

    #[test]
    fn only_the_devices_with_a_cable_are_missed_while_they_are_away() {
        let mut rig = rig([(Source::Master, out("umc", 0)), (deck_of("flx4", 0), Sink::Deck { deck: 0 })]);
        rig.observe(&[card("umc", 4, 4), controller("flx4", 4), card("usb key", 2, 0)]);
        let away = |devices: &[Device]| {
            rig.away(devices).iter().map(|k| (k.key.to_string(), k.controller.is_some())).collect::<Vec<_>>()
        };
        assert_eq!(away(&[]), [("umc".to_owned(), false), ("flx4".to_owned(), true)]);
        assert_eq!(away(&[controller("flx4", 4)]), [("umc".to_owned(), false)]);
        let midi_alone =
            Device { key: DeviceKey::new("flx4 midi"), drivers: Vec::new(), ..controller("flx4", 0) };
        assert_eq!(
            away(&[midi_alone]),
            [("umc".to_owned(), false)],
            "its cables are on the one that is there"
        );
    }

    #[test]
    fn the_devices_met_long_ago_are_forgotten_unless_they_have_a_cable() {
        let mut rig = rig([(Source::Master, out("first", 0))]);
        rig.observe(&[card("first", 2, 0)]);
        for n in 0..2 * KNOWN_KEPT {
            rig.observe(&[card(&format!("card {n}"), 2, 0)]);
        }
        assert_eq!(rig.known.len(), KNOWN_KEPT + 1);
        assert_eq!(rig.known.last().unwrap().key.as_str(), "first");
    }
}

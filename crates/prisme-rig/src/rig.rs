//! The rig as the DJ keeps it: the cables, and what was chosen of each device.

use crate::device::{Device, DeviceKey, Known, Setup};
use crate::ports::{Cable, ControlPart, Refusal, Sink, Source};
use crate::usual::Met;
use prisme_audio_io::Backend;
use prisme_control::Wires;
use serde::de::IgnoredAny;
use serde::{Deserialize, Deserializer, Serialize};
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
    #[serde(deserialize_with = "those_read")]
    pub cables: Vec<Cable>,
    /// What was chosen of each device: its driver, its period.
    #[serde(deserialize_with = "setups_read")]
    pub setups: BTreeMap<DeviceKey, Setup>,
    /// The devices met, the last first.
    #[serde(deserialize_with = "those_read")]
    pub known: Vec<Known>,
    /// The controllers met, whose usual cables are not laid by themselves again.
    pub met: Met,
    /// The simulated record is on the schematic, cabled or not.
    pub simulated: bool,
    /// Where the nodes of the schematic are, by name.
    pub layout: BTreeMap<String, Position>,
}

/// A thing kept of the rig, which another version of Prisme may have written otherwise: one that
/// cannot be read does not take the others with it.
#[derive(Deserialize)]
#[serde(untagged)]
enum Kept<T> {
    Read(T),
    Unknown(IgnoredAny),
}

impl<T> Kept<T> {
    fn read(self) -> Option<T> {
        match self {
            Kept::Read(thing) => Some(thing),
            Kept::Unknown(_) => None,
        }
    }
}

fn those_read<'de, D: Deserializer<'de>, T: Deserialize<'de>>(kept: D) -> Result<Vec<T>, D::Error> {
    Ok(Vec::<Kept<T>>::deserialize(kept)?.into_iter().filter_map(Kept::read).collect())
}

fn setups_read<'de, D: Deserializer<'de>>(kept: D) -> Result<BTreeMap<DeviceKey, Setup>, D::Error> {
    let kept = BTreeMap::<DeviceKey, Kept<Setup>>::deserialize(kept)?;
    Ok(kept.into_iter().filter_map(|(device, setup)| Some((device, setup.read()?))).collect())
}

impl Rig {
    /// Joins `from` to `to`, with `decks` decks: the cable it takes the place of is cut.
    pub fn connect(&mut self, from: Source, to: Sink, decks: usize) -> Result<(), Refusal> {
        let cable = Cable { from, to };
        cable.check(decks)?;
        if !self.cables.contains(&cable) {
            self.cables.retain(|other| !cable.replaces(other));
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
        self.cables.iter().any(|c| c.device() == Some(device))
    }

    /// Whether a cable comes from `controller`.
    pub(crate) fn drives(&self, controller: &DeviceKey) -> bool {
        self.cables.iter().any(|c| c.controller() == Some(controller))
    }

    /// What `controller` drives of `decks` decks.
    pub fn wires_of(&self, controller: &DeviceKey, decks: usize) -> Wires {
        let mut wires = Wires::default();
        let own = self.cables.iter().filter(|c| c.controller() == Some(controller) && c.is_valid(decks));
        for cable in own {
            match (&cable.from, &cable.to) {
                (Source::Control { part: ControlPart::Deck { deck: own }, .. }, Sink::Deck { deck }) => {
                    if let Some(driven) = wires.decks.get_mut(usize::from(*own)) {
                        *driven = Some(usize::from(*deck));
                    }
                }
                _ => wires.mixer = true,
            }
        }
        wires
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
        self.cables.retain(|c| {
            c.device() != Some(device) && (controller.is_none() || c.controller() != controller.as_ref())
        });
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
    use prisme_engine::MAX_DECKS;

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
    fn the_cables_kept_are_read_again_but_those_of_another_version() {
        let mut rig = rig([(Source::Master, out("flx4", 0)), (deck_of("flx4", 0), Sink::Deck { deck: 0 })]);
        rig.observe(&[controller("flx4", 4), card("umc", 4, 4)]);
        rig.set_driver(&DeviceKey::new("flx4"), Some(Backend::Asio));
        let mut kept = serde_json::to_value(&rig).unwrap();
        assert_eq!(serde_json::from_value::<Rig>(kept.clone()).unwrap(), rig);
        kept["cables"][1]["to"]["kind"] = "teleport".into();
        kept["known"][0]["controller"]["access"] = "elsewhere".into();
        kept["setups"]["flx4"]["driver"] = "telepathy".into();
        let read: Rig = serde_json::from_value(kept).unwrap();
        assert_eq!((&read.cables[..], read.known.len()), (&rig.cables[..1], rig.known.len() - 1));
        assert!(read.setups.is_empty());
    }

    #[test]
    fn an_input_takes_one_sound_and_loses_the_one_it_had() {
        let mut rig = rig([(input("umc", 0), Sink::Deck { deck: 0 }), (input("umc", 0), Sink::Mic)]);
        rig.connect(input("umc", 1), Sink::Deck { deck: 0 }, 2).unwrap();
        assert_eq!(rig.cables.len(), 2);
        assert_eq!(rig.cables[1], Cable { from: input("umc", 1), to: Sink::Deck { deck: 0 } });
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
    fn a_deck_of_a_controller_drives_one_deck_and_a_deck_is_driven_by_several() {
        let mut rig = rig([
            (input("umc", 0), Sink::Deck { deck: 0 }),
            (deck_of("flx4", 0), Sink::Deck { deck: 0 }),
            (deck_of("sb2", 1), Sink::Deck { deck: 0 }),
            (mixer_of("flx4"), Sink::Mixer),
            (mixer_of("sb2"), Sink::Mixer),
        ]);
        assert_eq!(rig.cables.len(), 5, "beside the sound that comes in");
        rig.connect(deck_of("flx4", 0), Sink::Deck { deck: 2 }, 4).unwrap();
        assert_eq!(rig.cables.len(), 5, "moved");
        let wires = rig.wires_of(&DeviceKey::new("flx4"), 4);
        assert_eq!(wires, Wires { decks: [Some(2), None, None, None], mixer: true });
        assert_eq!(rig.wires_of(&DeviceKey::new("flx4"), 2).decks, [None; MAX_DECKS], "deck C is not in use");
        assert_eq!(rig.wires_of(&DeviceKey::new("sb2"), 4).decks, [None, Some(0), None, None]);
        assert_eq!(rig.wires_of(&DeviceKey::new("dv1"), 4), Wires::default());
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

//! The rig as the DJ keeps it: the cables, what was chosen of each device, and what was
//! left unwired on purpose.

use crate::device::{Device, DeviceKey, Known, Setup};
use crate::ports::{Cable, Refusal, Sink, Source};
use prisme_audio_io::Backend;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// How many devices are remembered, those with a cable aside.
const KNOWN_KEPT: usize = 16;

/// What the automatic wiring sees to: a hole there is filled, unless the DJ left it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(rename = "RigRole"))]
pub enum Role {
    /// Where a deck is heard: on the software mixer, or on outputs of its own.
    Deck {
        deck: u8,
    },
    Master,
    Headphones,
    Record,
    /// Where a deck reads its turntable: a card's inputs, or the simulated one.
    Turntable {
        deck: u8,
    },
}

/// What the DJ asked the schematic to show though no cable asks for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(rename = "SchematicItem"))]
pub enum Shown {
    /// The booth's monitors.
    Booth,
    Mic,
    Aux,
    /// The turntables' inputs of the decks.
    Turntables,
    /// The simulated turntable.
    Simulated,
}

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
    /// Devices left out of the wiring that is laid by itself.
    pub declined: Vec<DeviceKey>,
    /// Roles the DJ cut the last cable of: nothing lays one again.
    pub unwired: Vec<Role>,
    /// What the schematic shows apart from what the cables need.
    pub shown: Vec<Shown>,
    /// Devices the schematic shows though no cable goes to them.
    pub revealed: Vec<DeviceKey>,
    /// Where the nodes of the schematic are, by name.
    pub layout: BTreeMap<String, Position>,
}

impl Cable {
    /// The role the cable fills for the automatic wiring, if any.
    fn role(&self) -> Option<Role> {
        match (&self.from, &self.to) {
            (Source::Deck { deck }, Sink::Mixer { .. } | Sink::Output { .. }) => {
                Some(Role::Deck { deck: *deck })
            }
            (Source::Master, Sink::Output { .. }) => Some(Role::Master),
            (Source::Headphones, Sink::Output { .. }) => Some(Role::Headphones),
            (Source::Master | Source::Input { .. }, Sink::Record) => Some(Role::Record),
            (Source::Input { .. } | Source::Simulated, Sink::Turntable { deck }) => {
                Some(Role::Turntable { deck: *deck })
            }
            _ => None,
        }
    }

    /// The device the cable goes to or comes from, if any.
    pub fn device(&self) -> Option<&DeviceKey> {
        match (&self.from, &self.to) {
            (Source::Input { device, .. }, _) | (_, Sink::Output { device, .. }) => Some(device),
            _ => None,
        }
    }
}

impl Rig {
    /// Joins `from` to `to`, with `decks` decks. A sink that takes one cable loses the one it
    /// had; a cable already there is left as it is.
    pub fn connect(&mut self, from: Source, to: Sink, decks: usize) -> Result<(), Refusal> {
        let cable = Cable { from, to };
        cable.check(decks)?;
        if self.cables.contains(&cable) {
            return Ok(());
        }
        if cable.to.takes_one() {
            let replaced = |c: &Cable| c.to == cable.to;
            self.cables.retain(|c| !replaced(c));
        }
        if let Some(role) = cable.role() {
            self.unwired.retain(|r| *r != role);
        }
        self.cables.push(cable);
        Ok(())
    }

    /// Cuts the cable from `from` to `to`; the last one of a role cut leaves the role unwired.
    pub fn disconnect(&mut self, from: &Source, to: &Sink) {
        let Some(at) = self.cables.iter().position(|c| c.from == *from && c.to == *to) else { return };
        let cut = self.cables.remove(at);
        if let Some(role) = cut.role() {
            let remains = self.cables.iter().any(|c| c.role() == Some(role));
            if !remains && !self.unwired.contains(&role) {
                self.unwired.push(role);
            }
        }
    }

    pub fn cables_from<'a>(&'a self, from: &'a Source) -> impl Iterator<Item = &'a Cable> {
        self.cables.iter().filter(move |c| c.from == *from)
    }

    pub fn cables_to<'a>(&'a self, to: &'a Sink) -> impl Iterator<Item = &'a Cable> {
        self.cables.iter().filter(move |c| c.to == *to)
    }

    pub fn is_unwired(&self, role: Role) -> bool {
        self.unwired.contains(&role)
    }

    /// Whether the schematic shows `item`: the DJ asked for it, or a cable needs it.
    pub fn shows(&self, item: Shown) -> bool {
        self.shown.contains(&item) || self.cables.iter().any(|c| Self::needs(c, item))
    }

    fn needs(cable: &Cable, item: Shown) -> bool {
        matches!(
            (&cable.from, &cable.to, item),
            (Source::Booth, _, Shown::Booth)
                | (_, Sink::Mic, Shown::Mic)
                | (_, Sink::Aux, Shown::Aux)
                | (_, Sink::Turntable { .. }, Shown::Turntables)
                | (Source::Simulated, _, Shown::Simulated)
        )
    }

    /// Whether the schematic shows the device `key`: a cable goes to it, a controller comes with
    /// it, it is what the system plays on, or the DJ asked for it.
    pub fn sees(&self, device: &Device) -> bool {
        device.controller.is_some()
            || device.is_default
            || self.revealed.contains(&device.key)
            || self.uses(&device.key)
    }

    pub fn reveal(&mut self, device: &DeviceKey) {
        if !self.revealed.contains(device) {
            self.revealed.push(device.clone());
        }
    }

    pub fn conceal(&mut self, device: &DeviceKey) {
        self.revealed.retain(|d| d != device);
    }

    pub fn show(&mut self, item: Shown) {
        if !self.shown.contains(&item) {
            self.shown.push(item);
        }
    }

    /// Hides `item`, the cables it needs cut.
    pub fn hide(&mut self, item: Shown) {
        self.shown.retain(|s| *s != item);
        let needing: Vec<Cable> = self.cables.iter().filter(|c| Self::needs(c, item)).cloned().collect();
        for cable in needing {
            self.disconnect(&cable.from, &cable.to);
        }
    }

    /// Whether any cable goes to or comes from `device`.
    pub fn uses(&self, device: &DeviceKey) -> bool {
        self.cables.iter().any(|c| c.device() == Some(device))
    }

    pub fn setup_of(&self, device: &DeviceKey) -> Setup {
        self.setups.get(device).copied().unwrap_or_default()
    }

    pub fn set_driver(&mut self, device: &DeviceKey, driver: Option<Backend>) {
        self.setups.entry(device.clone()).or_default().driver = driver;
        self.tidy_setup(device);
    }

    pub fn set_buffer(&mut self, device: &DeviceKey, frames: Option<u32>) {
        self.setups.entry(device.clone()).or_default().buffer_frames = frames;
        self.tidy_setup(device);
    }

    fn tidy_setup(&mut self, device: &DeviceKey) {
        if self.setups.get(device) == Some(&Setup::default()) {
            self.setups.remove(device);
        }
    }

    /// Leaves `device` out of the wiring laid by itself, its cables cut: it is no longer asked
    /// for, and is not offered again.
    pub fn decline(&mut self, device: &DeviceKey) {
        self.cut_all(device);
        if !self.declined.contains(device) {
            self.declined.push(device.clone());
        }
    }

    /// Forgets `device`: its cables, its setup and its name, as if it had never been plugged
    /// in.
    pub fn forget(&mut self, device: &DeviceKey) {
        self.cut_all(device);
        self.setups.remove(device);
        self.known.retain(|k| k.key != *device);
        self.declined.retain(|d| d != device);
        self.revealed.retain(|d| d != device);
        self.layout.remove(device.as_str());
    }

    /// Takes `device` back into the wiring laid by itself.
    pub fn accept(&mut self, device: &DeviceKey) {
        self.declined.retain(|d| d != device);
    }

    fn cut_all(&mut self, device: &DeviceKey) {
        let touching: Vec<Cable> =
            self.cables.iter().filter(|c| c.device() == Some(device)).cloned().collect();
        for cable in touching {
            self.disconnect(&cable.from, &cable.to);
        }
    }

    /// Remembers the devices plugged in now, the last met first.
    pub fn observe(&mut self, devices: &[Device]) {
        for device in devices.iter().rev() {
            self.known.retain(|k| k.key != device.key);
            self.known.insert(0, Known { key: device.key.clone(), name: device.name.clone() });
        }
        let mut kept = 0;
        let cables = self.cables.clone();
        let used = |key: &DeviceKey| cables.iter().any(|c| c.device() == Some(key));
        self.known.retain(|k| {
            kept += 1;
            kept <= KNOWN_KEPT || used(&k.key)
        });
    }

    /// The devices known and not plugged in among `devices`.
    pub fn absent<'a>(&'a self, devices: &'a [Device]) -> impl Iterator<Item = &'a Known> {
        self.known.iter().filter(move |k| !devices.iter().any(|d| d.key == k.key))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device::testing::card;
    use crate::ports::Span;

    fn out(device: &str, pair: u16) -> Sink {
        Sink::Output { device: DeviceKey::new(device), span: Span::pair(pair) }
    }

    #[test]
    fn a_sink_that_takes_one_cable_loses_the_one_it_had() {
        let mut rig = Rig::default();
        let input = |pair| Source::Input { device: DeviceKey::new("umc"), span: Span::pair(pair) };
        rig.connect(input(0), Sink::Turntable { deck: 0 }, 2).unwrap();
        rig.connect(input(1), Sink::Turntable { deck: 0 }, 2).unwrap();
        assert_eq!(rig.cables, [Cable { from: input(1), to: Sink::Turntable { deck: 0 } }]);
    }

    #[test]
    fn outputs_add_up_and_a_source_plays_on_several() {
        let mut rig = Rig::default();
        for (from, to) in
            [(Source::Master, out("a", 0)), (Source::Master, out("b", 0)), (Source::Headphones, out("a", 0))]
        {
            rig.connect(from, to, 2).unwrap();
        }
        assert_eq!(rig.cables.len(), 3);
        rig.connect(Source::Master, out("a", 0), 2).unwrap();
        assert_eq!(rig.cables.len(), 3, "the same cable twice is one");
    }

    #[test]
    fn a_cable_that_cannot_be_is_refused_and_leaves_the_rig_alone() {
        let mut rig = Rig::default();
        assert_eq!(rig.connect(Source::Master, Sink::Mic, 2), Err(Refusal::Incompatible));
        assert_eq!(rig.connect(Source::Deck { deck: 2 }, out("a", 0), 2), Err(Refusal::NoDeck));
        assert!(rig.cables.is_empty());
    }

    #[test]
    fn the_last_cable_cut_of_a_role_leaves_it_unwired_until_one_is_laid_again() {
        let mut rig = Rig::default();
        rig.connect(Source::Headphones, out("a", 1), 2).unwrap();
        rig.connect(Source::Headphones, out("b", 1), 2).unwrap();
        rig.disconnect(&Source::Headphones, &out("a", 1));
        assert!(!rig.is_unwired(Role::Headphones), "one is left");
        rig.disconnect(&Source::Headphones, &out("b", 1));
        assert!(rig.is_unwired(Role::Headphones));
        rig.connect(Source::Headphones, out("a", 1), 2).unwrap();
        assert!(!rig.is_unwired(Role::Headphones));
        rig.disconnect(&Source::Headphones, &out("c", 0));
        assert!(rig.cables.len() == 1, "a cable that is not there is cut already");
    }

    #[test]
    fn a_device_forgotten_takes_its_cables_its_setup_and_its_name() {
        let mut rig = Rig::default();
        let key = DeviceKey::new("a");
        rig.observe(&[card("a", 4, 4), card("b", 2, 0)]);
        rig.connect(Source::Master, out("a", 0), 2).unwrap();
        rig.connect(Source::Master, out("b", 0), 2).unwrap();
        rig.set_driver(&key, Some(Backend::Asio));
        rig.layout.insert("a".into(), Position { x: 1.0, y: 2.0 });
        rig.forget(&key);
        assert_eq!(rig.cables.len(), 1);
        assert!(rig.setups.is_empty() && rig.layout.is_empty());
        assert_eq!(rig.known.iter().map(|k| k.key.as_str()).collect::<Vec<_>>(), ["b"]);
        assert!(!rig.is_unwired(Role::Master), "master still goes to b");
    }

    #[test]
    fn a_device_declined_is_left_out_until_it_is_taken_back() {
        let mut rig = Rig::default();
        let key = DeviceKey::new("a");
        rig.connect(Source::Master, out("a", 0), 2).unwrap();
        rig.decline(&key);
        assert!(rig.cables.is_empty() && rig.declined == [key.clone()]);
        assert!(rig.is_unwired(Role::Master), "cut by the DJ: not laid again by itself");
        rig.accept(&key);
        assert!(rig.declined.is_empty());
    }

    #[test]
    fn what_the_dj_added_is_shown_with_or_without_a_cable_until_it_is_hidden() {
        let mut rig = Rig::default();
        assert!(!rig.shows(Shown::Mic) && !rig.shows(Shown::Booth));
        rig.show(Shown::Booth);
        rig.show(Shown::Booth);
        assert!(rig.shows(Shown::Booth) && rig.shown.len() == 1);
        let input = Source::Input { device: DeviceKey::new("a"), span: Span::mono(2) };
        rig.connect(input.clone(), Sink::Mic, 2).unwrap();
        assert!(rig.shows(Shown::Mic), "a cable needs it");
        rig.hide(Shown::Mic);
        assert!(!rig.shows(Shown::Mic) && rig.cables.is_empty());
        rig.hide(Shown::Booth);
        assert!(!rig.shows(Shown::Booth));
    }

    #[test]
    fn a_setup_back_to_the_defaults_is_not_kept() {
        let mut rig = Rig::default();
        let key = DeviceKey::new("a");
        rig.set_buffer(&key, Some(128));
        rig.set_driver(&key, Some(Backend::Asio));
        assert_eq!(rig.setup_of(&key), Setup { driver: Some(Backend::Asio), buffer_frames: Some(128) });
        rig.set_buffer(&key, None);
        rig.set_driver(&key, None);
        assert!(rig.setups.is_empty());
    }

    #[test]
    fn the_devices_met_are_remembered_the_last_first_and_a_cabled_one_is_never_dropped() {
        let mut rig = Rig::default();
        rig.connect(Source::Master, out("old", 0), 2).unwrap();
        rig.observe(&[card("old", 2, 0)]);
        for n in 0..30 {
            rig.observe(&[card(&format!("card {n}"), 2, 0)]);
        }
        assert_eq!(rig.known.len(), KNOWN_KEPT + 1);
        assert_eq!(rig.known[0].key.as_str(), "card 29");
        assert!(rig.known.iter().any(|k| k.key.as_str() == "old"));
        let present = [card("card 29", 2, 0)];
        assert_eq!(rig.absent(&present).count(), KNOWN_KEPT);
    }
}

//! The devices there are to wire: what the system offers, and the controllers that go with them.

use prisme_audio_io::Backend;
use serde::{Deserialize, Serialize};
use std::fmt;

/// What tells a device from another, kept from one plug to the next: its card as the system
/// tells it apart (see `prisme_audio_io::Card`).
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(type = "string"))]
pub struct DeviceKey(String);

impl DeviceKey {
    pub fn new(key: impl Into<String>) -> Self {
        Self(key.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for DeviceKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// A device of a driver, as its system names it: by its id it is found again, by its name too
/// where the id changed (see `prisme_audio_io::DeviceRef`).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(rename = "DeviceHandle"))]
pub struct Handle {
    pub id: String,
    pub name: String,
}

/// One way to reach a device's sound, a driver's.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(rename = "RigDriver"))]
pub struct Driver {
    pub backend: Backend,
    /// Its outputs, if it has some.
    pub output: Option<Handle>,
    pub input: Option<Handle>,
    /// How many channels each side has.
    pub outputs: u16,
    pub inputs: u16,
    pub sample_rate: u32,
    /// The periods the driver accepts (frames), when it says.
    pub buffer_range: Option<(u32, u32)>,
}

/// A half of a controller that has a deck either side of its mixer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(rename = "ControllerHalf"))]
pub enum Half {
    Left,
    Right,
}

/// A part of a controller, and the decks it drives.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(rename = "ControllerSide"))]
pub struct ControllerSide {
    /// None for a controller all in one block.
    pub half: Option<Half>,
    pub decks: Vec<u8>,
}

/// A controller that comes with a device: one USB cable carries its MIDI and its sound.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(rename = "RigController"))]
pub struct Controller {
    /// The MIDI or HID port it is opened on; none while only its card is there, which the system
    /// may show first.
    pub port: Option<String>,
    /// What Prisme knows it as.
    pub model: String,
    /// Its faders and crossfader are for the software to mix by: it has no mixer of its own.
    pub mixes_in_software: bool,
    /// It mixes the cue and the master itself in the headphones plugged into it.
    pub mixes_headphones: bool,
    pub sides: Vec<ControllerSide>,
    /// It is open: Prisme does what it sends.
    pub open: bool,
}

/// A device plugged in now: a sound card, and the controller that goes with it, or a controller
/// alone (its `drivers` then empty).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(rename = "RigDevice"))]
pub struct Device {
    pub key: DeviceKey,
    pub name: String,
    /// The drivers that reach it, the best first.
    pub drivers: Vec<Driver>,
    pub controller: Option<Controller>,
    /// The computer's own sound.
    pub computer: bool,
    /// It is part of the computer, or of no hardware (a virtual card), where the system tells.
    pub built_in: bool,
}

impl Device {
    /// What the DJ calls it: the controller it is, else the card.
    pub fn title(&self) -> &str {
        self.controller.as_ref().map_or(&self.name, |c| &c.model)
    }

    /// What the rig keeps of it to tell it again.
    pub fn known(&self) -> Known {
        Known { key: self.key.clone(), name: self.title().to_owned(), all_in_one: self.all_in_one() }
    }

    /// The driver `chosen` if the device has it, else the best.
    pub fn driver(&self, chosen: Option<Backend>) -> Option<&Driver> {
        chosen.and_then(|b| self.drivers.iter().find(|d| d.backend == b)).or_else(|| self.drivers.first())
    }

    /// Has the system's driver come before the others, for want of the one that was.
    pub fn prefer_the_systems(&mut self) {
        self.drivers.sort_by_key(|d| d.backend != Backend::SYSTEM);
    }

    pub fn outputs(&self, chosen: Option<Backend>) -> usize {
        self.driver(chosen).map_or(0, |d| usize::from(d.outputs))
    }

    pub fn inputs(&self, chosen: Option<Backend>) -> usize {
        self.driver(chosen).map_or(0, |d| usize::from(d.inputs))
    }

    /// Its inputs a turntable can be plugged into: the only pair of a controller is its
    /// microphone's.
    pub fn line_inputs(&self, chosen: Option<Backend>) -> usize {
        match self.inputs(chosen) {
            0..=2 if self.controller.is_some() => 0,
            inputs => inputs,
        }
    }

    /// A controller that is open and drives `deck`.
    pub fn drives(&self, deck: u8) -> bool {
        let controller = self.controller.as_ref().filter(|c| c.open);
        controller.is_some_and(|c| c.sides.iter().any(|side| side.decks.contains(&deck)))
    }

    /// A controller with no mixer of its own, whose faders are Prisme's.
    pub fn all_in_one(&self) -> bool {
        self.controller.as_ref().is_some_and(|c| c.mixes_in_software)
    }

    /// An interface made for DJs: four outputs, or more through a driver that shows the card's
    /// own channels and not a computer's speakers: outputs 3-4 are the headphones' there, and
    /// not the centre and the subwoofer of a surround. Nothing built into the computer is one, nor
    /// whatever plays the computer's own sound.
    pub fn dj_interface(&self, chosen: Option<Backend>) -> bool {
        let Some(driver) = self.driver(chosen).filter(|_| !self.built_in && !self.computer) else {
            return false;
        };
        let own_channels = matches!(driver.backend, Backend::Asio | Backend::Usb | Backend::WasapiExclusive);
        driver.outputs >= 4 && (driver.outputs == 4 || own_channels)
    }
}

/// A device met before, which may be plugged in or not.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(rename = "KnownDevice"))]
pub struct Known {
    pub key: DeviceKey,
    pub name: String,
    /// It is a controller Prisme mixes for (see [`Device::all_in_one`]).
    #[serde(default)]
    pub all_in_one: bool,
}

/// What the DJ chose for a device.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(rename = "DeviceSetup"))]
pub struct Setup {
    /// The driver, or the best one.
    pub driver: Option<Backend>,
    /// The period asked of the driver, in frames, or its own.
    pub buffer_frames: Option<u32>,
}

#[cfg(test)]
pub(crate) mod testing {
    use super::*;

    pub fn driver(backend: Backend, outputs: u16, inputs: u16) -> Driver {
        let handle =
            |kind: &str| Handle { id: format!("{backend}-{kind}"), name: format!("{backend} {kind}") };
        Driver {
            backend,
            output: (outputs > 0).then(|| handle("out")),
            input: (inputs > 0).then(|| handle("in")),
            outputs,
            inputs,
            sample_rate: 48_000,
            buffer_range: None,
        }
    }

    /// A sound card on the system's driver.
    pub fn card(name: &str, outputs: u16, inputs: u16) -> Device {
        Device {
            key: DeviceKey::new(name),
            name: name.to_owned(),
            drivers: vec![driver(Backend::Wasapi, outputs, inputs)],
            controller: None,
            computer: false,
            built_in: false,
        }
    }

    /// A controller and its sound card, a microphone's pair of inputs on it, `mixes_in_software`
    /// if it has no mixer of its own.
    pub fn controller(name: &str, outputs: u16, mixes_in_software: bool) -> Device {
        let side = |half, deck| ControllerSide { half: Some(half), decks: vec![deck] };
        let controller = Controller {
            port: Some(name.to_owned()),
            model: name.to_owned(),
            mixes_in_software,
            mixes_headphones: false,
            sides: vec![side(Half::Left, 0), side(Half::Right, 1)],
            open: true,
        };
        Device { controller: Some(controller), ..card(name, outputs, 2) }
    }
}

#[cfg(test)]
mod tests {
    use super::testing::*;
    use super::*;

    #[test]
    fn the_driver_asked_for_is_used_if_the_device_has_it() {
        let mut device = card("UMC", 4, 4);
        device.drivers.push(driver(Backend::Asio, 10, 10));
        assert_eq!(device.driver(None).unwrap().backend, Backend::Wasapi, "the best first");
        assert_eq!(device.driver(Some(Backend::Asio)).unwrap().backend, Backend::Asio);
        assert_eq!(device.outputs(Some(Backend::Asio)), 10);
        assert_eq!(
            device.driver(Some(Backend::Jack)).unwrap().backend,
            Backend::Wasapi,
            "not there: the best"
        );
    }

    #[test]
    fn a_dj_interface_is_not_a_computers_surround() {
        assert!(card("DJ", 4, 4).dj_interface(None));
        assert!(!card("Speakers", 2, 0).dj_interface(None));
        assert!(!card("5.1", 6, 0).dj_interface(None));
        assert!(!Device { built_in: true, ..card("Front and rear", 4, 2) }.dj_interface(None));
        assert!(!Device { computer: true, ..card("Front and rear", 4, 0) }.dj_interface(None));
        let mut asio = card("Big", 10, 10);
        asio.drivers = vec![driver(Backend::Asio, 10, 10)];
        assert!(asio.dj_interface(None));
        asio.drivers = vec![driver(Backend::Usb, 8, 8)];
        assert!(asio.dj_interface(None), "a card Prisme drives itself shows its own channels");
        asio.drivers = vec![driver(Backend::Asio, 2, 2)];
        assert!(!asio.dj_interface(None));
    }

    #[test]
    fn a_turntable_is_plugged_into_an_interface_or_a_controller_with_more_than_a_microphone() {
        let lines = |device: Device| device.line_inputs(None);
        assert_eq!([lines(card("SL 1", 2, 2)), lines(card("UMC", 4, 4))], [2, 4]);
        assert_eq!(lines(controller("DDJ-FLX4", 4, true)), 0);
        let sx = Device { drivers: vec![driver(Backend::Wasapi, 4, 4)], ..controller("DDJ-SX", 4, true) };
        assert_eq!(lines(sx), 4);
    }

    #[test]
    fn a_controller_without_a_mixer_of_its_own_is_all_in_one() {
        assert!(controller("DDJ-FLX4", 4, true).all_in_one());
        assert!(!controller("DDJ-400", 4, false).all_in_one());
        assert!(!card("UMC", 4, 4).all_in_one());
    }
}

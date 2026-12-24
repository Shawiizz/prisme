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

/// A controller that comes with a device: one USB cable carries its MIDI and its sound.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(rename = "RigController"))]
pub struct Controller {
    /// The MIDI or HID port it is opened on.
    pub port: String,
    /// What Prisme knows it as.
    pub model: String,
    /// Its faders and crossfader are for the software to mix by: it has no mixer of its own.
    pub mixes_in_software: bool,
    /// It mixes the cue and the master itself in the headphones plugged into it.
    pub mixes_headphones: bool,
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
    /// What the system plays on by default.
    pub is_default: bool,
    /// It is part of the computer, or of no hardware (a virtual card), where the system tells.
    pub built_in: bool,
}

impl Device {
    /// What the rig keeps of it to tell it again.
    pub fn known(&self) -> Known {
        Known { key: self.key.clone(), name: self.name.clone() }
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

    /// A controller with no mixer of its own, whose faders are Prisme's.
    pub fn all_in_one(&self) -> bool {
        self.controller.as_ref().is_some_and(|c| c.mixes_in_software)
    }

    /// An interface made for DJs: four outputs, or more through a driver that shows the card's
    /// own channels and not a computer's speakers: outputs 3-4 are the headphones' there, and
    /// not the centre and the subwoofer of a surround. Nothing built into the computer is one, nor
    /// whatever the computer plays on.
    pub fn dj_interface(&self, chosen: Option<Backend>) -> bool {
        let Some(driver) = self.driver(chosen).filter(|_| !self.built_in && !self.is_default) else {
            return false;
        };
        let own_channels = matches!(driver.backend, Backend::Asio | Backend::Usb | Backend::WasapiExclusive);
        driver.outputs >= 4 && (driver.outputs == 4 || own_channels)
    }
}

/// A device met before, which may be plugged in or not.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(rename = "KnownDevice"))]
pub struct Known {
    pub key: DeviceKey,
    pub name: String,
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
            is_default: false,
            built_in: false,
        }
    }

    /// A controller and its sound card, `mixes_in_software` if it has no mixer of its own.
    pub fn controller(name: &str, outputs: u16, mixes_in_software: bool) -> Device {
        let (port, model) = (name.to_owned(), name.to_owned());
        let controller = Controller { port, model, mixes_in_software, mixes_headphones: false };
        Device { controller: Some(controller), ..card(name, outputs, 0) }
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
        assert!(!Device { is_default: true, ..card("Front and rear", 4, 0) }.dj_interface(None));
        let mut asio = card("Big", 10, 10);
        asio.drivers = vec![driver(Backend::Asio, 10, 10)];
        assert!(asio.dj_interface(None));
        asio.drivers = vec![driver(Backend::Usb, 8, 8)];
        assert!(asio.dj_interface(None), "a card Prisme drives itself shows its own channels");
        asio.drivers = vec![driver(Backend::Asio, 2, 2)];
        assert!(!asio.dj_interface(None));
    }

    #[test]
    fn a_controller_without_a_mixer_of_its_own_is_all_in_one() {
        assert!(controller("DDJ-FLX4", 4, true).all_in_one());
        assert!(!controller("DDJ-400", 4, false).all_in_one());
        assert!(!card("UMC", 4, 4).all_in_one());
    }
}

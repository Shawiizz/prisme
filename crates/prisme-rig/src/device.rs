//! The devices there are to wire: the sound devices the system offers, and the controllers.

use crate::ports::Span;
use prisme_audio_io::Backend;
use serde::{Deserialize, Serialize};
use std::fmt;

/// What tells a device from another, kept from one plug to the next: its name, whatever port it is
/// plugged into.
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
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Handle {
    pub id: String,
    pub name: String,
}

/// A side of a device: what it plays, or what comes in by it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(rename = "DeviceSide"))]
pub enum Side {
    Inputs,
    Outputs,
}

/// Channels a driver opens at once: an endpoint of the system, or a side of a card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stream {
    /// None for what the system plays on, or listens to, by default.
    pub handle: Option<Handle>,
    /// What the system calls it on its card ("OUT 1-2").
    pub name: String,
    pub channels: u16,
}

/// One way to reach a device's sound, a driver's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Driver {
    pub backend: Backend,
    /// Its outputs, the channels of a stream numbered after those of the one before.
    pub outputs: Vec<Stream>,
    pub inputs: Vec<Stream>,
    pub sample_rate: u32,
    /// The periods the driver accepts (frames), when it says.
    pub buffer_range: Option<(u32, u32)>,
}

impl Driver {
    pub fn streams(&self, side: Side) -> &[Stream] {
        match side {
            Side::Inputs => &self.inputs,
            Side::Outputs => &self.outputs,
        }
    }

    pub fn channels(&self, side: Side) -> usize {
        self.streams(side).iter().map(|s| usize::from(s.channels)).sum()
    }

    /// The stream `span` is on, all of it, and where `span` begins there.
    pub fn stream_at(&self, side: Side, span: Span) -> Option<(&Stream, usize)> {
        let first = usize::from(span.first);
        let mut offset = 0;
        self.streams(side).iter().find_map(|stream| {
            let from = offset;
            offset += usize::from(stream.channels);
            (from <= first && span.end() <= offset).then(|| (stream, first - from))
        })
    }

    /// What can be cabled of a side, with the stream it is on: channels two by two, and the one
    /// left alone of an input.
    pub fn spans(&self, side: Side) -> Vec<(Span, &Stream)> {
        let mut offset = 0;
        let mut spans = Vec::new();
        for stream in self.streams(side) {
            let pairs = (0..stream.channels / 2).map(|n| Span { first: offset + 2 * n, stereo: true });
            let alone = (stream.channels % 2 == 1 && side == Side::Inputs)
                .then(|| Span::mono(offset + stream.channels - 1));
            spans.extend(pairs.chain(alone).map(|span| (span, stream)));
            offset += stream.channels;
        }
        spans
    }
}

/// Whether what a controller sends reaches Prisme.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(rename = "ControllerAccess"))]
pub enum Access {
    /// It is not opened yet.
    #[default]
    Unopened,
    Open,
    /// Another program holds it.
    Held,
    /// The DJ turned it off.
    Off,
}

/// A controller, and what of it can be wired.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(rename = "RigController"))]
pub struct Controller {
    /// How its cables name it.
    pub key: DeviceKey,
    /// The MIDI or HID port it is opened on; none while only its card is there, which the system
    /// may show first.
    pub port: Option<String>,
    /// What Prisme knows it as.
    pub model: String,
    /// The decks it has, as it numbers them (0 for its first).
    pub decks: Vec<u8>,
    /// It has a deck either side of its mixer: its first and its third on the left.
    pub two_sides: bool,
    /// It has keys, or faders, of no deck.
    pub mixer: bool,
    /// It has no mixer of its own: its card is for its speakers and its headphones.
    pub mixes_in_software: bool,
    pub access: Access,
    /// How many keys the DJ taught Prisme, of a model it does not know: they drive what was chosen
    /// then, with no cable. None for a model it knows.
    pub taught: Option<usize>,
}

/// A device plugged in now: something that plays or listens, the controller that comes with it, or
/// a controller alone (its `drivers` then empty).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Device {
    pub key: DeviceKey,
    pub name: String,
    /// The card it is of, where its name does not say: for what is in the computer.
    pub card: Option<String>,
    /// It is in the computer, or in a program of it.
    pub computer: bool,
    /// The drivers that reach it, the best first.
    pub drivers: Vec<Driver>,
    pub controller: Option<Controller>,
}

impl Device {
    /// What the DJ calls it: the controller it is, else the card.
    pub fn title(&self) -> &str {
        self.controller.as_ref().map_or(&self.name, |c| &c.model)
    }

    /// The driver `chosen` if the device has it, else the best.
    pub fn driver(&self, chosen: Option<Backend>) -> Option<&Driver> {
        chosen.and_then(|b| self.drivers.iter().find(|d| d.backend == b)).or_else(|| self.drivers.first())
    }

    /// What the rig keeps of it to show its cables while it is away.
    pub fn known(&self) -> Known {
        let controller =
            self.controller.clone().map(|c| Controller { port: None, access: Access::Unopened, ..c });
        let Device { key, name, card, computer, .. } = self.clone();
        Known { key, name, card, computer, controller }
    }
}

/// A device met before, which may be plugged in or not.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(rename = "KnownDevice"))]
pub struct Known {
    pub key: DeviceKey,
    pub name: String,
    pub card: Option<String>,
    pub computer: bool,
    pub controller: Option<Controller>,
}

impl Known {
    /// The device it was, with no driver to reach it.
    pub fn away(&self) -> Device {
        let Known { key, name, card, computer, controller } = self.clone();
        Device { key, name, card, computer, drivers: Vec::new(), controller }
    }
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

#[cfg(any(test, feature = "testing"))]
pub mod testing {
    //! Devices for the tests.

    use super::*;

    pub fn stream(name: &str, channels: u16) -> Stream {
        Stream { handle: Some(Handle { id: name.into(), name: name.into() }), name: name.into(), channels }
    }

    /// A driver with a stream of `outputs` channels and one of `inputs`, those that have any.
    pub fn driver(backend: Backend, outputs: u16, inputs: u16) -> Driver {
        let side = |kind: &str, channels: u16| {
            (channels > 0).then(|| stream(&format!("{backend} {kind}"), channels)).into_iter().collect()
        };
        Driver {
            backend,
            outputs: side("out", outputs),
            inputs: side("in", inputs),
            sample_rate: 48_000,
            buffer_range: None,
        }
    }

    /// A sound card on the system's driver.
    pub fn card(name: &str, outputs: u16, inputs: u16) -> Device {
        let own = |mut driver: Driver| {
            for stream in driver.outputs.iter_mut().chain(&mut driver.inputs) {
                stream.handle = Some(Handle { id: format!("{name} {}", stream.name), name: name.into() });
            }
            driver
        };
        Device {
            key: DeviceKey::new(name),
            name: name.to_owned(),
            card: None,
            computer: false,
            drivers: vec![own(driver(Backend::SYSTEM, outputs, inputs))],
            controller: None,
        }
    }

    /// Something the computer plays on or listens to.
    pub fn of_the_computer(name: &str, outputs: u16, inputs: u16) -> Device {
        Device { computer: true, card: Some("Chipset".into()), ..card(name, outputs, inputs) }
    }

    /// A controller with a deck either side of its mixer, and its sound card with a microphone.
    pub fn controller(name: &str, outputs: u16) -> Device {
        let controller = Controller {
            key: DeviceKey::new(name),
            port: Some(name.to_owned()),
            model: name.to_owned(),
            decks: vec![0, 1],
            two_sides: true,
            mixer: true,
            mixes_in_software: true,
            access: Access::Open,
            taught: None,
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
        let of = |chosen| device.driver(chosen).unwrap().backend;
        assert_eq!(of(None), Backend::SYSTEM, "the best first");
        assert_eq!(of(Some(Backend::Asio)), Backend::Asio);
        assert_eq!(of(Some(Backend::Jack)), Backend::SYSTEM, "not there: the best");
    }

    #[test]
    fn the_channels_of_a_card_run_on_from_one_stream_to_the_next() {
        let mut scarlett = driver(Backend::SYSTEM, 0, 0);
        scarlett.outputs = vec![stream("OUT 1-2", 2), stream("OUT 3-4", 2)];
        scarlett.inputs = vec![stream("IN 1", 1), stream("IN 2-3", 2)];
        assert_eq!((scarlett.channels(Side::Outputs), scarlett.channels(Side::Inputs)), (4, 3));
        let spans = |side| {
            let spans = scarlett.spans(side).into_iter();
            spans.map(|(span, s)| (span, s.name.as_str())).collect::<Vec<_>>()
        };
        assert_eq!(spans(Side::Outputs), [(Span::pair(0), "OUT 1-2"), (Span::pair(1), "OUT 3-4")]);
        let after_the_first = Span { first: 1, stereo: true };
        assert_eq!(spans(Side::Inputs), [(Span::mono(0), "IN 1"), (after_the_first, "IN 2-3")]);
        let at = |side, span| scarlett.stream_at(side, span).map(|(s, first)| (s.name.as_str(), first));
        assert_eq!(at(Side::Outputs, Span::pair(1)), Some(("OUT 3-4", 0)));
        assert_eq!(at(Side::Inputs, after_the_first), Some(("IN 2-3", 0)));
        assert_eq!(at(Side::Inputs, Span::mono(2)), Some(("IN 2-3", 1)));
        assert_eq!(at(Side::Inputs, Span::pair(0)), None, "across two streams");
        assert_eq!(at(Side::Outputs, Span::pair(2)), None, "beyond the last");
    }

    #[test]
    fn an_output_alone_is_no_place_to_play_in_stereo() {
        assert_eq!(driver(Backend::SYSTEM, 3, 0).spans(Side::Outputs).len(), 1);
        assert!(driver(Backend::SYSTEM, 1, 0).spans(Side::Outputs).is_empty());
    }

    #[test]
    fn a_device_away_is_what_it_was_with_nothing_to_reach_it_by() {
        let flx4 = controller("DDJ-FLX4", 4);
        let away = flx4.known().away();
        assert_eq!((away.key.as_str(), away.title()), ("DDJ-FLX4", "DDJ-FLX4"));
        assert!(away.drivers.is_empty());
        let controller = away.controller.unwrap();
        assert_eq!((controller.port, controller.access), (None, Access::Unopened));
        assert_eq!(controller.decks, [0, 1]);
    }
}

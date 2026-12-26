//! What is plugged in, as the rig sees it: each card with all it has, each thing the computer plays
//! on or listens to, a program's (a virtual cable) among them, and the controllers.

use super::matching::{comes_with, controller_name, driver_of, natural, same_card, words_shared};
use crate::{controller_profiles, dev_startup};
use prisme_audio_io::{
    base_device_name, computer_devices, list_devices, names_told, periods_held_alone, plain_device_name,
    Backend, CardKind, DeviceInfo, DeviceKind, Present,
};
use prisme_control::Model;
use prisme_rig::{Access, Controller, Device, DeviceKey, Driver, Handle, Known, Rig, Stream};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tracing::warn;

/// A controller plugged in, and the ports of its model that name the card it comes with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plugged {
    pub controller: Controller,
    pub ports: Vec<String>,
}

impl Plugged {
    /// A controller of `model`, called `key` by its cables, on `port`, `open` or not; without a
    /// port, only its card is there.
    pub fn of(model: &Model, key: DeviceKey, port: Option<&str>, access: Access) -> Self {
        let controller = Controller {
            key,
            port: port.map(str::to_owned),
            model: model.name.clone(),
            decks: model.decks().into_iter().map(|deck| deck as u8).collect(),
            two_sides: model.has_two_sides(),
            mixer: model.has_more_than_decks(),
            mixes_in_software: model.mixes_in_software(),
            access,
            taught: None,
        };
        Self { controller, ports: model.ports.clone() }
    }

    /// One Prisme does not know, on `port`, `taught` of its keys known by the DJ's word.
    pub fn unknown(key: DeviceKey, port: &str, access: Access, taught: usize) -> Self {
        let name = controller_name(port);
        let controller = Controller {
            key,
            port: Some(port.to_owned()),
            model: name.clone(),
            decks: Vec::new(),
            two_sides: false,
            mixer: false,
            mixes_in_software: false,
            access,
            taught: Some(taught),
        };
        Self { controller, ports: vec![name] }
    }
}

/// How the cables name the controllers on `ports`: by their names, wherever they are plugged in, the
/// second of a model told from the first.
pub fn controller_keys(ports: &[String]) -> Vec<DeviceKey> {
    let mut keys = Vec::new();
    for port in ports {
        keys.push(unique(&controller_name(port).to_lowercase(), &keys));
    }
    keys
}

/// The key `name`, numbered if `taken` has it.
fn unique(name: &str, taken: &[DeviceKey]) -> DeviceKey {
    let numbered = (2..).map(|n| DeviceKey::new(format!("{name} #{n}")));
    let mut keys = std::iter::once(DeviceKey::new(name)).chain(numbered);
    keys.find(|key| !taken.contains(key)).expect("the numbers do not end")
}

/// The devices there are now, `controllers` the controllers among them, those `rig` asks another driver
/// for reached through it too.
pub fn discover(controllers: &[Plugged], rig: &Rig) -> Vec<Device> {
    let mut devices = dev_startup::fake_devices().unwrap_or_else(|| devices_of(&listed(Backend::SYSTEM)));
    for Plugged { controller, ports } in controllers {
        let its_card = |d: &Device| d.controller.is_none() && !d.computer && comes_with(ports, &d.name);
        match (devices.iter_mut().find(|d| its_card(d)), controller.taught) {
            (Some(card), None) => card.controller = Some(controller.clone()),
            // the MIDI sockets of a card, with nothing plugged into them that Prisme was taught
            (Some(_), Some(0)) => {}
            _ => {
                let taken: Vec<DeviceKey> = devices.iter().map(|d| d.key.clone()).collect();
                devices.push(Device {
                    key: unique(controller.key.as_str(), &taken),
                    name: controller.model.clone(),
                    card: None,
                    computer: false,
                    drivers: Vec::new(),
                    controller: Some(controller.clone()),
                });
            }
        }
    }
    // the system shows the card of a controller before its MIDI
    for card in devices.iter_mut().filter(|d| d.controller.is_none() && !d.computer) {
        let model = controller_profiles::of(&card.name);
        card.controller =
            model.map(|model| Plugged::of(&model, card.key.clone(), None, Access::Unopened).controller);
    }
    for known in &rig.known {
        if let Some(backend) = added_by(rig, known) {
            devices.extend(alone(backend).into_iter().find(|d| d.key == known.key));
        }
    }
    for device in &mut devices {
        let chosen = rig.setup_of(&device.key).driver;
        if let Some(chosen) = chosen.filter(|b| device.drivers.iter().all(|d| d.backend != *b)) {
            device.drivers.extend(driver_of_device(device, chosen));
        }
    }
    devices
}

/// The driver `known`, of no card of the system, was put on the schematic by, if the DJ added it.
pub fn added_by(rig: &Rig, known: &Known) -> Option<Backend> {
    rig.setup_of(&known.key).driver.filter(|b| known.key == key_alone(*b, &known.name))
}

/// What the cards of a backend are, listed a moment ago: a driver may take a while to list.
static LISTED: Mutex<Vec<(Backend, Instant, Vec<DeviceInfo>)>> = Mutex::new(Vec::new());
const LISTED_FOR: Duration = Duration::from_secs(10);

fn listed(backend: Backend) -> Vec<DeviceInfo> {
    let mut cache = LISTED.lock().unwrap_or_else(|e| e.into_inner());
    cache.retain(|(_, at, _)| at.elapsed() < LISTED_FOR);
    if let Some((_, _, devices)) = cache.iter().find(|(b, ..)| *b == backend) {
        return devices.clone();
    }
    let list = if backend == Backend::SYSTEM { computer_devices() } else { list_devices(backend) };
    let devices = list.unwrap_or_else(|e| {
        warn!("the devices of {backend} not listed: {e}");
        Vec::new()
    });
    cache.push((backend, Instant::now(), devices.clone()));
    devices
}

/// Whether each of the devices the system tells of, `present`, is among those listed: one missing could
/// not be read.
pub fn read_all(present: &[Present]) -> bool {
    let cache = LISTED.lock().unwrap_or_else(|e| e.into_inner());
    let Some((_, _, listed)) = cache.iter().find(|(b, ..)| *b == Backend::SYSTEM) else { return true };
    let read = |p: &Present| listed.iter().any(|d| d.id == p.device.id && d.kind == p.kind);
    present.iter().all(read)
}

/// Forgets what was listed: the devices came or went.
pub fn forget_listed() {
    LISTED.lock().unwrap_or_else(|e| e.into_inner()).clear();
}

fn stream_of(info: &DeviceInfo) -> Stream {
    Stream {
        handle: Some(Handle { id: info.id.clone(), name: info.name.clone() }),
        name: plain_device_name(&info.label),
        channels: info.channels,
    }
}

/// The driver that lists `infos`, with their streams in the order of their names; none without any.
fn driver_with(infos: &[&DeviceInfo]) -> Option<Driver> {
    let side = |kind: DeviceKind| {
        let mut streams: Vec<Stream> =
            infos.iter().filter(|i| i.kind == kind && i.channels > 0).map(|i| stream_of(i)).collect();
        streams.sort_by_cached_key(|s| natural(&s.name));
        streams
    };
    let (outputs, inputs) = (side(DeviceKind::Output), side(DeviceKind::Input));
    // what is played on is what the periods are of
    let first = outputs.first().or(inputs.first())?.handle.clone()?;
    let first = infos.iter().find(|i| i.id == first.id)?;
    Some(Driver {
        backend: first.backend,
        outputs,
        inputs,
        sample_rate: first.sample_rate,
        buffer_range: first.buffer_range,
    })
}

/// The devices of the system's driver: a card plugged in is one, with all it has; what is in the
/// computer, or in a program of it, is a device each, since it may come and go apart (the headphones
/// plugged into it, a screen). The cards first, then the computer's own, then the programs'.
fn devices_of(listed: &[DeviceInfo]) -> Vec<Device> {
    let mut groups: Vec<(CardKind, String, Vec<&DeviceInfo>)> = Vec::new();
    for info in listed.iter().filter(|i| i.channels > 0) {
        let plugged = info.card.kind == CardKind::Plugged;
        // an output and an input of the computer by the same name are one device; two outputs are not
        let group = if plugged { info.card.id.clone() } else { base_device_name(&info.name) };
        let same = |(kind, id, infos): &&mut (CardKind, String, Vec<&DeviceInfo>)| {
            *kind == info.card.kind && *id == group && (plugged || infos.iter().all(|i| i.kind != info.kind))
        };
        match groups.iter_mut().find(same) {
            Some((.., infos)) => infos.push(info),
            None => groups.push((info.card.kind, group, vec![info])),
        }
    }
    let place = |kind: CardKind| match kind {
        CardKind::Plugged => 0,
        CardKind::BuiltIn => 1,
        CardKind::Virtual => 2,
    };
    groups.sort_by_cached_key(|(kind, _, infos)| {
        let name = if *kind == CardKind::Plugged { &infos[0].card.name } else { &infos[0].name };
        (place(*kind), natural(name))
    });
    let mut devices: Vec<Device> = Vec::new();
    for (kind, _, infos) in groups {
        let Some(driver) = driver_with(&infos) else { continue };
        let computer = kind != CardKind::Plugged;
        let (card, name) = (plain_device_name(&infos[0].card.name), plain_device_name(&infos[0].label));
        let key = if computer { base_device_name(&infos[0].name) } else { base_device_name(&card) };
        let taken: Vec<DeviceKey> = devices.iter().map(|d| d.key.clone()).collect();
        devices.push(Device {
            key: unique(&key, &taken),
            name: if computer { name.clone() } else { card.clone() },
            card: Some(card).filter(|card| computer && *card != name),
            computer,
            drivers: vec![driver],
            controller: None,
        });
    }
    #[cfg(mobile)]
    {
        devices.retain(|d| !d.computer);
        devices.push(the_phone());
    }
    devices
}

/// What the computer itself plays on and listens to now.
pub fn of_the_computer() -> Vec<Device> {
    devices_of(&listed(Backend::SYSTEM)).into_iter().filter(|d| d.computer).collect()
}

/// The phone itself: what it plays on at the moment, which it chooses.
#[cfg(mobile)]
fn the_phone() -> Device {
    let stream = |channels| Stream { handle: None, name: String::new(), channels };
    Device {
        key: DeviceKey::new("phone"),
        name: String::new(),
        card: None,
        computer: true,
        drivers: vec![Driver {
            backend: Backend::SYSTEM,
            outputs: vec![stream(2)],
            inputs: Vec::new(),
            sample_rate: 48_000,
            buffer_range: None,
        }],
        controller: None,
    }
}

/// How `device` is reached through `backend`, if its cards are there. An ASIO driver is one device for
/// both sides, loaded to be asked: none is unless one of them bears its name.
pub fn driver_of_device(device: &Device, backend: Backend) -> Option<Driver> {
    if backend == Backend::WasapiExclusive {
        return held_alone(device);
    }
    let may_be = names_told(backend).is_none_or(|names| may_be_among(&names, device));
    may_be.then(|| driver_among(&listed(backend), device)).flatten()
}

/// Whether one of the drivers called `names` may be that of `device`.
fn may_be_among(names: &[String], device: &Device) -> bool {
    names.iter().any(|name| driver_of(name, card_name(device)))
}

/// `device` held alone through the system's driver: its own streams, in the periods they take then.
fn held_alone(device: &Device) -> Option<Driver> {
    let shared = device.drivers.iter().find(|d| d.backend == Backend::SYSTEM)?;
    let first = shared.outputs.first().or(shared.inputs.first())?.handle.as_ref()?;
    let buffer_range = periods_held_alone(&first.id);
    Some(Driver { backend: Backend::WasapiExclusive, buffer_range, ..shared.clone() })
}

/// What the card of `device` is called, by which its drivers are told.
fn card_name(device: &Device) -> &str {
    device.card.as_ref().unwrap_or(&device.name)
}

/// The driver of `device` among the devices `listed`: those whose names are the nearest to its own.
fn driver_among(listed: &[DeviceInfo], device: &Device) -> Option<Driver> {
    let named = card_name(device);
    let likeness = |info: &DeviceInfo| {
        if same_card(&info.card.name, named) || same_card(&info.name, named) {
            usize::MAX
        } else {
            words_shared(&info.name, named)
        }
    };
    let nearest = listed.iter().map(likeness).max().filter(|&words| words > 0)?;
    let found: Vec<_> = listed.iter().filter(|i| likeness(i) == nearest).collect();
    driver_with(&found)
}

/// The key of a device that only its driver `backend` knows, `name` there.
fn key_alone(backend: Backend, name: &str) -> DeviceKey {
    DeviceKey::new(format!("{}:{}", backend.to_string().to_lowercase(), base_device_name(name)))
}

/// The devices of `backend` that are of no card the system shows (an ASIO driver that plays on
/// several cards or on none, the JACK server).
fn alone(backend: Backend) -> Vec<Device> {
    let cards = devices_of(&listed(Backend::SYSTEM));
    let listed = listed(backend);
    let of_a_card = |info: &DeviceInfo| {
        cards
            .iter()
            .filter(|d| !d.computer)
            .any(|d| same_card(&info.card.name, &d.name) || driver_of(&info.name, &d.name))
    };
    let mut found: Vec<Device> = Vec::new();
    for info in listed.iter().filter(|i| !of_a_card(i)) {
        let key = key_alone(backend, &info.name);
        if found.iter().any(|d| d.key == key) {
            continue;
        }
        let sides: Vec<_> = listed.iter().filter(|i| i.name == info.name).collect();
        let Some(driver) = driver_with(&sides) else { continue };
        found.push(Device {
            key,
            name: info.name.clone(),
            card: None,
            computer: false,
            drivers: vec![driver],
            controller: None,
        });
    }
    found
}

/// The devices of the other drivers of this system that are of no card it shows, each with its
/// driver: all of them are listed, which may load them.
pub fn driver_devices() -> Vec<(Device, Backend)> {
    let others = Backend::available().into_iter().filter(|b| !b.is_the_systems() && *b != Backend::Usb);
    others.flat_map(|backend| alone(backend).into_iter().map(move |device| (device, backend))).collect()
}

/// Every driver `device` can be reached through, the system's first; none if it neither plays nor
/// listens.
pub fn drivers_of(device: &Device) -> Vec<Driver> {
    let mut drivers = device.drivers.clone();
    if drivers.is_empty() {
        return drivers;
    }
    for backend in Backend::available() {
        if !drivers.iter().any(|d| d.backend == backend) {
            drivers.extend(driver_of_device(device, backend));
        }
    }
    drivers
}

#[cfg(test)]
mod tests {
    use super::*;
    use prisme_audio_io::Card;
    use prisme_rig::Side;

    /// A driver's side: two or more channels where it was read, none where only its name is known.
    fn side(name: &str, kind: DeviceKind, channels: u16) -> DeviceInfo {
        DeviceInfo {
            id: format!("asio:{name}"),
            name: name.into(),
            label: name.into(),
            card: Card { id: name.into(), name: name.into(), kind: CardKind::Plugged },
            kind,
            backend: Backend::Asio,
            channels,
            sample_rate: 48_000,
            buffer_range: None,
            is_default: false,
        }
    }

    /// The endpoint `name` of the card `card` of the system.
    fn endpoint(name: &str, card: &str, at: CardKind, kind: DeviceKind, channels: u16) -> DeviceInfo {
        DeviceInfo {
            id: format!("{kind:?} {name} {card}"),
            name: format!("{name} ({card})"),
            card: Card { id: card.into(), name: card.into(), kind: at },
            backend: Backend::SYSTEM,
            ..side(name, kind, channels)
        }
    }

    fn output(name: &str, card: &str, at: CardKind, channels: u16) -> DeviceInfo {
        endpoint(name, card, at, DeviceKind::Output, channels)
    }

    fn input(name: &str, card: &str, at: CardKind, channels: u16) -> DeviceInfo {
        endpoint(name, card, at, DeviceKind::Input, channels)
    }

    /// The names of the streams of `device`, its outputs then its inputs, with their channels.
    fn streams(device: &Device) -> [Vec<(&str, u16)>; 2] {
        let driver = &device.drivers[0];
        [&driver.outputs, &driver.inputs]
            .map(|side| side.iter().map(|s| (s.name.as_str(), s.channels)).collect())
    }

    #[test]
    fn a_card_is_one_device_and_what_is_in_the_computer_one_each() {
        use CardKind::{BuiltIn, Plugged, Virtual};
        let devices = devices_of(&[
            output("CABLE Input", "VB-Audio Virtual Cable", Virtual, 2),
            output("CABLE In 16ch", "VB-Audio Virtual Cable", Virtual, 2),
            input("CABLE Output", "VB-Audio Virtual Cable", Virtual, 2),
            output("Line", "2- DDJ-FLX4", Plugged, 4),
            input("Line", "2- DDJ-FLX4", Plugged, 2),
            output("Speakers", "Realtek(R) Audio", BuiltIn, 2),
            input("Microphone Array", "Realtek(R) Audio", BuiltIn, 2),
        ]);
        let shown: Vec<_> = devices
            .iter()
            .map(|d| (d.key.as_str(), d.name.as_str(), d.card.as_deref(), d.computer))
            .collect();
        let (realtek, cable) = (Some("Realtek(R) Audio"), Some("VB-Audio Virtual Cable"));
        assert_eq!(
            shown,
            [
                ("ddj-flx4", "DDJ-FLX4", None, false),
                ("microphone array (realtek(r) audio)", "Microphone Array", realtek, true),
                ("speakers (realtek(r) audio)", "Speakers", realtek, true),
                ("cable in 16ch (vb-audio virtual cable)", "CABLE In 16ch", cable, true),
                ("cable input (vb-audio virtual cable)", "CABLE Input", cable, true),
                ("cable output (vb-audio virtual cable)", "CABLE Output", cable, true),
            ]
        );
        assert_eq!(streams(&devices[0]), [vec![("Line", 4)], vec![("Line", 2)]]);
    }

    #[test]
    fn the_streams_of_a_card_are_in_the_order_of_their_numbers() {
        let umc = |name| output(name, "UMC404HD 192k", CardKind::Plugged, 2);
        let devices = devices_of(&[umc("OUT 11-12"), umc("OUT 3-4"), umc("OUT 1-2")]);
        assert_eq!(streams(&devices[0])[0], [("OUT 1-2", 2), ("OUT 3-4", 2), ("OUT 11-12", 2)]);
    }

    #[test]
    fn two_of_one_model_are_told_apart() {
        let screen = |n: u8| DeviceInfo {
            id: format!("wasapi:{n}"),
            ..output("EPSON PJ", "NVIDIA High Definition Audio", CardKind::BuiltIn, 2)
        };
        let keys = |listed: &[DeviceInfo]| -> Vec<String> {
            devices_of(listed).iter().map(|d| d.key.to_string()).collect()
        };
        let name = "epson pj (nvidia high definition audio)";
        assert_eq!(keys(&[screen(1), screen(2)]), [name.to_owned(), format!("{name} #2")]);
        let flx4 = |card: &str| output("Line", card, CardKind::Plugged, 4);
        assert_eq!(keys(&[flx4("DDJ-FLX4"), flx4("2- DDJ-FLX4")]), ["ddj-flx4", "ddj-flx4 #2"]);
        let of = |ports: [&str; 3]| -> Vec<String> {
            controller_keys(&ports.map(str::to_owned)).iter().map(ToString::to_string).collect()
        };
        let keys = ["ddj-flx4", "ddj-sb2", "ddj-flx4 #2"];
        assert_eq!(of(["DDJ-FLX4", "DDJ-SB2", "2- DDJ-FLX4"]), keys, "on Windows");
        let alsa =
            ["DDJ-FLX4:DDJ-FLX4 MIDI 1 24:0", "DDJ-SB2:DDJ-SB2 MIDI 1 28:0", "DDJ-FLX4:DDJ-FLX4 MIDI 1 32:0"];
        assert_eq!(of(alsa), keys, "on Linux");
    }

    #[test]
    fn the_card_of_a_controller_is_known_as_one_before_its_midi_comes() {
        let model = controller_profiles::of("2- DDJ-FLX4").expect("a DDJ-FLX4");
        let flx4 = Plugged::of(&model, DeviceKey::new("ddj-flx4"), None, Access::Unopened).controller;
        assert!(flx4.port.is_none());
        assert!(flx4.two_sides && flx4.mixer && flx4.mixes_in_software);
        assert_eq!(flx4.decks, [0, 1]);
    }

    #[test]
    fn the_driver_of_a_card_is_the_one_named_after_it() {
        let umc = prisme_rig::testing::card("UMC404HD 192k", 4, 4);
        let both = [DeviceKind::Output, DeviceKind::Input];
        let mut listed: Vec<_> = both.map(|kind| side("UMC ASIO Driver", kind, 10)).into();
        listed.push(side("Voicemeeter Virtual ASIO", DeviceKind::Output, 8));
        let asked = |infos: &[DeviceInfo]| {
            let driver = driver_among(infos, &umc)?;
            Some((driver.channels(Side::Outputs), driver.channels(Side::Inputs)))
        };
        assert_eq!(asked(&listed), Some((10, 10)));
        assert_eq!(asked(&listed[2..]), None, "that of another card");
        assert_eq!(asked(&[side("UMC ASIO Driver", DeviceKind::Output, 0)]), None, "never read");
    }

    #[test]
    fn a_driver_is_loaded_for_the_card_it_may_be_of_alone() {
        let installed = ["UMC ASIO Driver", "Voicemeeter Virtual ASIO"].map(str::to_owned);
        let card = |name| prisme_rig::testing::card(name, 4, 2);
        assert!(may_be_among(&installed, &card("UMC404HD 192k")));
        assert!(!may_be_among(&installed, &card("DDJ-FLX4")));
    }
}

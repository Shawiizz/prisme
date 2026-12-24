//! The devices plugged in, as the rig sees them: a sound card and the controller that comes with
//! it are one device.

use super::matching::{comes_with, driver_of, same_card, words_shared};
use crate::{controller_profiles, dev_startup};
use prisme_audio_io::{
    asio_drivers, base_device_name, list_devices, plain_device_name, Backend, CardKind, DeviceInfo,
    DeviceKind,
};
use prisme_control::Model;
use prisme_rig::{Controller, ControllerSide, Device, DeviceKey, Driver, Half, Handle, Rig};
use std::cmp::Reverse;
use std::collections::{BTreeMap, HashMap};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};
use tracing::warn;

/// A controller plugged in, and the ports of its model that name the card it comes with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plugged {
    pub controller: Controller,
    pub ports: Vec<String>,
}

impl Plugged {
    /// A controller of `model` on `port`, `open` or not; without a port, only its card is there.
    pub fn of(model: &Model, port: Option<&str>, open: bool) -> Self {
        let decks = model.decks().into_iter().map(|deck| deck as u8);
        let sides = if model.has_two_sides() {
            let (left, right) = decks.partition(|deck| deck % 2 == 0);
            [(Half::Left, left), (Half::Right, right)]
                .map(|(half, decks)| ControllerSide { half: Some(half), decks })
                .into()
        } else {
            vec![ControllerSide { half: None, decks: decks.collect() }]
        };
        let controller = Controller {
            port: port.map(str::to_owned),
            model: model.name.clone(),
            mixes_in_software: model.mixes_in_software(),
            mixes_headphones: model.mixes_headphones,
            sides,
            open,
        };
        Self { controller, ports: model.ports.clone() }
    }
}

/// The devices plugged in now, `controllers` the controllers among them, those `rig` asks other
/// drivers for reached through them too, and those of DJs through their maker's before any other.
pub fn discover(controllers: &[Plugged], rig: &Rig) -> Vec<Device> {
    let (mut devices, makers) = match dev_startup::fake_devices() {
        Some(fake) => (fake, Vec::new()),
        None => (cards(), asio_drivers()),
    };
    for Plugged { controller, ports } in controllers {
        let key = DeviceKey::new(base_device_name(controller.port.as_ref().unwrap_or(&controller.model)));
        let its_card = devices.iter().position(|d| d.controller.is_none() && comes_with(ports, &d.name));
        if let Some(at) = its_card {
            devices[at].controller = Some(controller.clone());
        } else if devices.iter().all(|d| d.key != key) {
            // one of a model that is there already goes with it
            devices.push(Device {
                key,
                name: controller.model.clone(),
                drivers: Vec::new(),
                controller: Some(controller.clone()),
                computer: false,
                built_in: false,
            });
        }
    }
    // the system shows the card of a controller before its MIDI
    for device in devices.iter_mut().filter(|d| d.controller.is_none() && !d.computer) {
        let model = controller_profiles::of(&device.name);
        device.controller = model.map(|model| Plugged::of(&model, None, false).controller);
    }
    if devices.iter().all(|d| !d.computer) {
        devices.extend(computer(&devices, &listed(Backend::SYSTEM)));
    }
    for known in &rig.known {
        let added = rig.setup_of(&known.key).driver.filter(|b| known.key == key_alone(*b, &known.name));
        if let Some(backend) = added {
            devices.extend(alone(backend).into_iter().find(|d| d.key == known.key));
        }
    }
    for device in &mut devices {
        match rig.setup_of(&device.key).driver {
            Some(chosen) if device.drivers.iter().all(|d| d.backend != chosen) => {
                device.drivers.extend(driver_of_device(device, chosen));
            }
            None if !device.computer
                && !device.built_in
                && makers.iter().any(|name| driver_of(name, &device.name)) =>
            {
                let makers = driver_of_device(device, Backend::Asio).filter(|d| d.outputs >= DJ_OUTPUTS);
                device.drivers.splice(0..0, makers);
            }
            _ => {}
        }
    }
    devices.sort_by(|a, b| a.key.cmp(&b.key));
    devices
}

/// The outputs of a card made for DJs, at least. A driver that bears a card's name and has fewer
/// may be one over whatever the computer plays on.
const DJ_OUTPUTS: u16 = 4;

/// What the cards of a backend are, listed a moment ago: a driver may take a while to list.
static LISTED: Mutex<Vec<(Backend, Instant, Vec<DeviceInfo>)>> = Mutex::new(Vec::new());
const LISTED_FOR: Duration = Duration::from_secs(10);

fn listed(backend: Backend) -> Vec<DeviceInfo> {
    let mut cache = LISTED.lock().unwrap_or_else(|e| e.into_inner());
    cache.retain(|(_, at, _)| at.elapsed() < LISTED_FOR);
    if let Some((_, _, devices)) = cache.iter().find(|(b, ..)| *b == backend) {
        return devices.clone();
    }
    let devices = list_devices(backend).unwrap_or_else(|e| {
        warn!("the devices of {backend} not listed: {e}");
        Vec::new()
    });
    cache.push((backend, Instant::now(), devices.clone()));
    devices
}

/// Forgets what was listed: the devices came or went.
pub fn forget_listed() {
    LISTED.lock().unwrap_or_else(|e| e.into_inner()).clear();
}

/// The cards of the system's driver, an interface's outputs and inputs being one card.
fn cards() -> Vec<Device> {
    let mut found: BTreeMap<DeviceKey, Device> = BTreeMap::new();
    for info in best_first(&listed(Backend::SYSTEM)) {
        let device = found.entry(card_key(info)).or_insert_with_key(|key| Device {
            key: key.clone(),
            name: plain_device_name(&info.card.name),
            drivers: Vec::new(),
            controller: None,
            computer: false,
            built_in: info.card.kind != CardKind::Plugged,
        });
        add_side(device, info);
    }
    found.into_values().collect()
}

fn card_key(info: &DeviceInfo) -> DeviceKey {
    DeviceKey::new(base_device_name(&info.card.name))
}

/// The devices of `infos` that have channels, those to know a card by first: the output the system
/// plays on, else the one with the most channels, and the input with the most.
fn best_first(infos: &[DeviceInfo]) -> Vec<&DeviceInfo> {
    let mut infos: Vec<_> = infos.iter().filter(|i| i.channels > 0).collect();
    infos.sort_by_key(|i| (Reverse(i.kind == DeviceKind::Output && i.is_default), Reverse(i.channels)));
    infos
}

/// The key of the computer's own sound.
const COMPUTER: &str = "computer";

/// The computer's own sound among the devices `listed`: what the system plays on by default, that
/// the audio follows as it changes (a headset connected takes the sound). A card for DJs plugged
/// in, which the system may take for its default, is none of the computer's: its own card is.
fn computer(cards: &[Device], listed: &[DeviceInfo]) -> Option<Device> {
    let outputs = || listed.iter().filter(|i| i.kind == DeviceKind::Output && i.channels > 0);
    let for_djs = |info: &&DeviceInfo| {
        let key = card_key(info);
        cards.iter().any(|d| d.key == key && (d.controller.is_some() || d.dj_interface(None)))
    };
    let default = outputs().find(|i| i.is_default).filter(|i| !for_djs(i));
    let own = || {
        let built_in = outputs().filter(|i| i.card.kind == CardKind::BuiltIn);
        built_in.max_by_key(|i| i.speakers).or_else(|| {
            let mut others = outputs().filter(|i| i.card.kind == CardKind::Plugged && !for_djs(i));
            others.next().filter(|_| others.next().is_none())
        })
    };
    let info = default.or_else(own)?;
    let built_in = info.card.kind == CardKind::BuiltIn;
    Some(Device {
        key: DeviceKey::new(COMPUTER),
        name: plain_device_name(if built_in { &info.name } else { &info.card.name }),
        drivers: vec![Driver {
            backend: Backend::SYSTEM,
            output: default.is_none().then(|| handle_of(info)),
            input: None,
            outputs: info.channels.min(2),
            inputs: 0,
            sample_rate: info.sample_rate,
            buffer_range: info.buffer_range,
        }],
        controller: None,
        computer: true,
        built_in,
    })
}

fn handle_of(info: &DeviceInfo) -> Handle {
    Handle { id: info.id.clone(), name: info.name.clone() }
}

/// Adds to `device` the side `info` is of it, on its driver, unless it has that one already.
fn add_side(device: &mut Device, info: &DeviceInfo) {
    let at = match device.drivers.iter().position(|d| d.backend == info.backend) {
        Some(at) => at,
        None => {
            device.drivers.push(Driver {
                backend: info.backend,
                output: None,
                input: None,
                outputs: 0,
                inputs: 0,
                sample_rate: info.sample_rate,
                buffer_range: None,
            });
            device.drivers.len() - 1
        }
    };
    let driver = &mut device.drivers[at];
    match info.kind {
        DeviceKind::Output if driver.output.is_none() => {
            driver.output = Some(handle_of(info));
            driver.outputs = info.channels;
            driver.sample_rate = info.sample_rate;
            driver.buffer_range = info.buffer_range;
        }
        DeviceKind::Input if driver.input.is_none() => {
            driver.input = Some(handle_of(info));
            driver.inputs = info.channels;
        }
        _ => {}
    }
}

/// How cards were last reached through a driver: an ASIO one that plays keeps the others, and
/// itself at times, from being read.
type Reached = HashMap<(DeviceKey, Backend), Driver>;
static REACHED: LazyLock<Mutex<Reached>> = LazyLock::new(Mutex::default);

/// How `device` is reached through `backend`, if its cards are there: the devices of that driver
/// whose names are its own. An ASIO driver is one device for both sides.
pub fn driver_of_device(device: &Device, backend: Backend) -> Option<Driver> {
    let mut reached = REACHED.lock().unwrap_or_else(|e| e.into_inner());
    driver_among(&listed(backend), device, backend, &mut reached)
}

/// [`driver_of_device`] among the devices `listed`; as it was `reached` before if its driver is
/// listed by its name alone.
fn driver_among(
    listed: &[DeviceInfo],
    device: &Device,
    backend: Backend,
    reached: &mut Reached,
) -> Option<Driver> {
    let likeness = |info: &DeviceInfo| {
        let same = same_card(&info.card.name, &device.name) || same_card(&info.name, &device.name);
        if same {
            usize::MAX
        } else {
            words_shared(&info.name, &device.name)
        }
    };
    let nearest = listed.iter().map(likeness).max().filter(|&words| words > 0)?;
    let mut found = Device {
        key: device.key.clone(),
        name: device.name.clone(),
        drivers: Vec::new(),
        controller: None,
        computer: false,
        built_in: false,
    };
    for info in best_first(listed).into_iter().filter(|i| likeness(i) == nearest) {
        add_side(&mut found, info);
    }
    let key = (found.key, backend);
    match found.drivers.into_iter().find(|d| d.backend == backend) {
        Some(driver) => {
            reached.insert(key, driver.clone());
            Some(driver)
        }
        None => reached.get(&key).cloned(),
    }
}

/// The key of a device that only its driver `backend` knows, `name` there.
fn key_alone(backend: Backend, name: &str) -> DeviceKey {
    DeviceKey::new(format!("{}:{}", backend.to_string().to_lowercase(), base_device_name(name)))
}

/// The devices of `backend` that are of no card the system shows (an ASIO driver that plays on
/// several cards or on none, the JACK server).
fn alone(backend: Backend) -> Vec<Device> {
    let cards = cards();
    let mut found: BTreeMap<DeviceKey, Device> = BTreeMap::new();
    for info in best_first(&listed(backend)) {
        let of_a_card = |d: &Device| same_card(&info.card.name, &d.name) || driver_of(&info.name, &d.name);
        if cards.iter().any(of_a_card) {
            continue;
        }
        let key = key_alone(backend, &info.name);
        let device = found.entry(key.clone()).or_insert_with(|| Device {
            key,
            name: info.name.clone(),
            drivers: Vec::new(),
            controller: None,
            computer: false,
            built_in: false,
        });
        add_side(device, info);
    }
    found.into_values().collect()
}

/// The devices of the other drivers of this system that are of no card it shows, each with its
/// driver: all of them are listed, which may load them.
pub fn driver_devices() -> Vec<(Device, Backend)> {
    let others = Backend::available().into_iter().filter(|b| *b != Backend::SYSTEM && *b != Backend::Usb);
    others.flat_map(|backend| alone(backend).into_iter().map(move |device| (device, backend))).collect()
}

/// Every driver `device` can be reached through, the one it is given first: each other driver of
/// this system is listed, which may load it.
pub fn drivers_of(device: &Device) -> Vec<Driver> {
    let mut drivers = device.drivers.clone();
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

    /// A driver's side: two or more channels where it was read, none where only its name is known.
    fn side(name: &str, kind: DeviceKind, channels: u16) -> DeviceInfo {
        DeviceInfo {
            id: format!("asio:{name}"),
            name: name.into(),
            card: Card { id: name.into(), name: name.into(), kind: CardKind::Plugged },
            kind,
            backend: Backend::Asio,
            channels,
            sample_rate: 48_000,
            buffer_range: None,
            is_default: false,
            speakers: false,
        }
    }

    /// An output of the system: the endpoint `name` of `card`.
    fn output(name: &str, card: &str, kind: CardKind, channels: u16) -> DeviceInfo {
        DeviceInfo {
            id: format!("wasapi:{name}"),
            name: format!("{name} ({card})"),
            card: Card { id: card.into(), name: card.into(), kind },
            backend: Backend::SYSTEM,
            speakers: name == "Speakers",
            ..side(name, DeviceKind::Output, channels)
        }
    }

    fn card_of(info: &DeviceInfo) -> Device {
        let mut device = Device {
            key: card_key(info),
            name: plain_device_name(&info.card.name),
            drivers: Vec::new(),
            controller: None,
            computer: false,
            built_in: info.card.kind != CardKind::Plugged,
        };
        add_side(&mut device, info);
        device
    }

    #[test]
    fn the_computer_is_what_the_system_plays_on_or_its_own_card_where_that_is_for_djs() {
        let default = |info: &DeviceInfo| DeviceInfo { is_default: true, ..info.clone() };
        let screen = output("Screen", "HDMI", CardKind::BuiltIn, 2);
        let speakers = output("Speakers", "Realtek(R) Audio", CardKind::BuiltIn, 6);
        let cable = output("Speakers", "Virtual Cable", CardKind::Virtual, 2);
        let headset = output("Headphones", "2- WH-1000XM4", CardKind::Plugged, 2);
        let flx4 = output("Line", "2- DDJ-FLX4", CardKind::Plugged, 4);
        let heard = |listed: &[DeviceInfo]| {
            let cards: Vec<Device> = listed.iter().map(card_of).collect();
            let computer = computer(&cards, listed)?;
            assert!(computer.computer && computer.outputs(None) == 2);
            let chosen = computer.drivers[0].output.as_ref().map(|handle| handle.id.clone());
            Some((computer.name, computer.built_in, chosen))
        };
        let followed = |name: &str, built_in| Some((name.to_owned(), built_in, None));
        assert_eq!(
            heard(&[flx4.clone(), default(&speakers)]),
            followed("Speakers (Realtek(R) Audio)", true),
            "followed as it changes"
        );
        assert_eq!(heard(&[speakers.clone(), default(&headset)]), followed("WH-1000XM4", false));
        assert_eq!(
            heard(&[cable.clone(), speakers.clone(), screen, default(&flx4)]),
            Some(("Speakers (Realtek(R) Audio)".into(), true, Some("wasapi:Speakers".into()))),
            "the system went to the controller as it was plugged in"
        );
        assert_eq!(
            heard(&[headset, default(&flx4)]).map(|(name, ..)| name).as_deref(),
            Some("WH-1000XM4"),
            "all there is besides"
        );
        assert_eq!(heard(&[cable, default(&flx4)]), None, "it has no sound of its own");
    }

    #[test]
    fn the_card_of_a_controller_is_known_as_one_before_its_midi_comes() {
        let model = controller_profiles::of("2- DDJ-FLX4").expect("a DDJ-FLX4");
        let Controller { port, sides, open, mixes_in_software, .. } =
            Plugged::of(&model, None, false).controller;
        assert!(port.is_none() && !open && mixes_in_software);
        let halves: Vec<_> = sides.into_iter().map(|side| (side.half, side.decks)).collect();
        assert_eq!(halves, [(Some(Half::Left), vec![0]), (Some(Half::Right), vec![1])]);
        let dv1 = controller_profiles::of("CMD DV-1").expect("a CMD DV-1");
        let [whole] = &Plugged::of(&dv1, Some("CMD DV-1"), true).controller.sides[..] else {
            panic!("one block")
        };
        assert!(whole.half.is_none() && whole.decks.contains(&0));
    }

    #[test]
    fn a_driver_that_cannot_be_read_while_one_plays_is_as_it_was_read_before() {
        let card = Device {
            key: DeviceKey::new("umc404hd 192k"),
            name: "UMC404HD 192k".into(),
            drivers: Vec::new(),
            controller: None,
            computer: false,
            built_in: false,
        };
        let listed = |channels| {
            let both = [DeviceKind::Output, DeviceKind::Input];
            let mut infos: Vec<_> = both.map(|kind| side("UMC ASIO Driver", kind, channels)).into();
            infos.push(side("Voicemeeter Virtual ASIO", DeviceKind::Output, 8));
            infos
        };
        let mut reached = Reached::new();
        let mut asked = |infos: &[DeviceInfo]| {
            let driver = driver_among(infos, &card, Backend::Asio, &mut reached)?;
            Some((driver.outputs, driver.inputs))
        };
        assert_eq!(asked(&listed(0)), None, "never read");
        assert_eq!(asked(&listed(4)), Some((4, 4)));
        assert_eq!(asked(&listed(0)), Some((4, 4)), "it plays, or another does");
        assert_eq!(asked(&listed(4)[2..]), None, "no longer installed");
    }
}

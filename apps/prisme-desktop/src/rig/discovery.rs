//! What is plugged in, as the rig sees it: each card with all it has, each thing the computer plays
//! on or listens to, a program's (a virtual cable) among them, and the controllers.

use super::matching::{comes_with, driver_of, natural, same_card, words_shared};
use crate::{controller_profiles, dev_startup};
use prisme_audio_io::{
    asio_drivers, base_device_name, list_devices, plain_device_name, Backend, CardKind, DeviceInfo,
    DeviceKind,
};
use prisme_control::Model;
use prisme_rig::{Access, Controller, Device, DeviceKey, Driver, Handle, Rig, Side, Stream};
use std::collections::HashMap;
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
        };
        Self { controller, ports: model.ports.clone() }
    }
}

/// How the cables name the controllers on `ports`: by their names, wherever they are plugged in, the
/// second of a model told from the first.
pub fn controller_keys(ports: &[String]) -> Vec<DeviceKey> {
    let mut keys = Vec::new();
    for port in ports {
        keys.push(unique(&base_device_name(port), &keys));
    }
    keys
}

/// The key `name`, numbered if `taken` has it.
fn unique(name: &str, taken: &[DeviceKey]) -> DeviceKey {
    let numbered = (2..).map(|n| DeviceKey::new(format!("{name} #{n}")));
    let mut keys = std::iter::once(DeviceKey::new(name)).chain(numbered);
    keys.find(|key| !taken.contains(key)).expect("the numbers do not end")
}

/// The devices plugged in now, `controllers` the controllers among them, those `rig` asks other
/// drivers for reached through them too, and those with many outputs through their maker's before
/// any other.
pub fn discover(controllers: &[Plugged], rig: &Rig) -> Vec<Device> {
    let (mut devices, makers) = match dev_startup::fake_devices() {
        Some(fake) => (fake, Vec::new()),
        None => (devices_of(&listed(Backend::SYSTEM)), asio_drivers()),
    };
    for Plugged { controller, ports } in controllers {
        let its_card = |d: &Device| d.controller.is_none() && !d.computer && comes_with(ports, &d.name);
        match devices.iter_mut().find(|d| its_card(d)) {
            Some(card) => card.controller = Some(controller.clone()),
            None => devices.push(Device {
                key: controller.key.clone(),
                name: controller.model.clone(),
                card: None,
                computer: false,
                drivers: Vec::new(),
                controller: Some(controller.clone()),
            }),
        }
    }
    // the system shows the card of a controller before its MIDI
    for card in devices.iter_mut().filter(|d| d.controller.is_none() && !d.computer) {
        let model = controller_profiles::of(&card.name);
        card.controller =
            model.map(|model| Plugged::of(&model, card.key.clone(), None, Access::Unopened).controller);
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
            None if !device.computer && makers.iter().any(|name| driver_of(name, &device.name)) => {
                let makers = driver_of_device(device, Backend::Asio);
                let makers = makers.filter(|d| d.channels(Side::Outputs) >= MANY_OUTPUTS);
                device.drivers.splice(0..0, makers);
            }
            _ => {}
        }
    }
    devices
}

/// The outputs from which a card is reached through its maker's driver by itself. A driver that
/// bears a card's name and has fewer may be one over whatever the computer plays on.
const MANY_OUTPUTS: usize = 4;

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

/// What the endpoint `info` is called on its card: Windows adds the card's name to it
/// ("OUT 1-2 (UMC404HD 192k)").
fn endpoint_name(info: &DeviceInfo) -> &str {
    let card = info.name.strip_suffix(')').and_then(|name| name.strip_suffix(info.card.name.as_str()));
    card.and_then(|name| name.strip_suffix(" (")).filter(|name| !name.is_empty()).unwrap_or(&info.name)
}

/// The channels the name of an endpoint tells it has, after what it calls them: "OUT 1-4" has 1 to
/// 4 of "OUT ".
fn told_channels(name: &str) -> Option<(&str, u32, u32)> {
    let (from, to) = name.rsplit_once('-')?;
    let word = from.trim_end_matches(|c: char| c.is_ascii_digit());
    Some((word, from[word.len()..].parse().ok()?, to.parse().ok()?))
}

/// Whether another endpoint of its card has the channels of `info` and more: a card may show its
/// outputs two by two and all together.
fn shown_twice(info: &DeviceInfo, listed: &[DeviceInfo]) -> bool {
    let Some((word, first, last)) = told_channels(endpoint_name(info)) else { return false };
    listed.iter().any(|other| {
        let wider = |(theirs, from, to): (&str, u32, u32)| {
            theirs == word && from <= first && last <= to && to - from > last - first
        };
        let same_side = other.card.id == info.card.id && other.kind == info.kind;
        same_side && other.channels > info.channels && told_channels(endpoint_name(other)).is_some_and(wider)
    })
}

fn stream_of(info: &DeviceInfo) -> Stream {
    Stream {
        handle: Some(Handle { id: info.id.clone(), name: info.name.clone() }),
        name: plain_device_name(endpoint_name(info)),
        channels: info.channels,
    }
}

/// The driver `backend` with the streams of `infos`, in the order of their names; none without any.
fn driver_with(backend: Backend, infos: &[&DeviceInfo]) -> Option<Driver> {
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
        backend,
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
    let one_each =
        |info: &DeviceInfo| if cfg!(windows) { !shown_twice(info, listed) } else { best(info, listed) };
    let mut groups: Vec<(CardKind, String, Vec<&DeviceInfo>)> = Vec::new();
    for info in listed.iter().filter(|i| i.channels > 0 && one_each(i)) {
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
        let Some(driver) = driver_with(Backend::SYSTEM, &infos) else { continue };
        let computer = kind != CardKind::Plugged;
        let (card, name) =
            (plain_device_name(&infos[0].card.name), plain_device_name(endpoint_name(infos[0])));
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

/// Whether `info` is the one to reach its side of its card by, where the system shows a card under
/// many names: the first of those with the most channels.
fn best(info: &DeviceInfo, listed: &[DeviceInfo]) -> bool {
    let same_side = |i: &&DeviceInfo| i.card.id == info.card.id && i.kind == info.kind;
    let widest = listed.iter().filter(same_side).rev().max_by_key(|i| i.channels);
    widest.is_some_and(|i| i.id == info.id)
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

/// How cards were last reached through a driver: an ASIO one that plays keeps the others, and
/// itself at times, from being read.
type Reached = HashMap<(DeviceKey, Backend), Driver>;
static REACHED: LazyLock<Mutex<Reached>> = LazyLock::new(Mutex::default);

/// How `device` is reached through `backend`, if its cards are there. An ASIO driver is one device for
/// both sides.
pub fn driver_of_device(device: &Device, backend: Backend) -> Option<Driver> {
    let mut reached = REACHED.lock().unwrap_or_else(|e| e.into_inner());
    driver_among(&listed(backend), device, backend, &mut reached)
}

/// [`driver_of_device`] among the devices `listed`: the endpoints of the system it has already, held
/// alone, else those whose names are the nearest to its own; as it was `reached` before if its driver
/// is listed by its name alone.
fn driver_among(
    listed: &[DeviceInfo],
    device: &Device,
    backend: Backend,
    reached: &mut Reached,
) -> Option<Driver> {
    if backend == Backend::WasapiExclusive {
        let own = device.drivers.iter().find(|d| d.backend == Backend::SYSTEM)?;
        let ids: Vec<&str> =
            own.outputs.iter().chain(&own.inputs).flat_map(|s| &s.handle).map(|h| h.id.as_str()).collect();
        let held: Vec<_> = listed.iter().filter(|i| ids.contains(&i.id.as_str())).collect();
        return driver_with(backend, &held);
    }
    let named = device.card.as_ref().unwrap_or(&device.name);
    let likeness = |info: &DeviceInfo| {
        if same_card(&info.card.name, named) || same_card(&info.name, named) {
            usize::MAX
        } else {
            words_shared(&info.name, named)
        }
    };
    let nearest = listed.iter().map(likeness).max().filter(|&words| words > 0)?;
    let found: Vec<_> = listed.iter().filter(|i| likeness(i) == nearest).collect();
    let key = (device.key.clone(), backend);
    match driver_with(backend, &found) {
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
        let Some(driver) = driver_with(backend, &sides) else { continue };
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
    let shown = [Backend::SYSTEM, Backend::Usb, Backend::WasapiExclusive];
    let others = Backend::available().into_iter().filter(|b| !shown.contains(b));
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
        }
    }

    /// The endpoint `name` of the card `card` of the system.
    fn endpoint(name: &str, card: &str, at: CardKind, kind: DeviceKind, channels: u16) -> DeviceInfo {
        DeviceInfo {
            id: format!("wasapi:{kind:?} {name} {card}"),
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

    #[cfg(windows)]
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

    #[cfg(windows)]
    #[test]
    fn the_outputs_a_card_shows_two_by_two_and_all_together_are_shown_once() {
        let umc = |name, channels| output(name, "UMC404HD 192k", CardKind::Plugged, channels);
        let devices = devices_of(&[umc("OUT 1-2", 2), umc("OUT 1-4", 4), umc("OUT 3-4", 2)]);
        assert_eq!(streams(&devices[0]), [vec![("OUT 1-4", 4)], vec![]]);
        let devices = devices_of(&[umc("OUT 11-12", 2), umc("OUT 3-4", 2), umc("OUT 1-2", 2)]);
        assert_eq!(streams(&devices[0])[0], [("OUT 1-2", 2), ("OUT 3-4", 2), ("OUT 11-12", 2)]);
        let spdif = output("SPDIF", "UMC404HD 192k", CardKind::Plugged, 2);
        assert_eq!(streams(&devices_of(&[umc("OUT 1-4", 4), spdif])[0])[0].len(), 2, "another output");
    }

    #[cfg(windows)]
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
        let ports = ["DDJ-FLX4", "DDJ-SB2", "2- DDJ-FLX4"].map(str::to_owned);
        let keys: Vec<String> = controller_keys(&ports).iter().map(ToString::to_string).collect();
        assert_eq!(keys, ["ddj-flx4", "ddj-sb2", "ddj-flx4 #2"]);
    }

    #[test]
    fn a_card_under_many_names_is_reached_by_the_one_with_the_most_channels() {
        let pcm = |id: &str, channels| DeviceInfo {
            id: id.into(),
            ..output("PCH", "alsa:PCH", CardKind::BuiltIn, channels)
        };
        let listed = [pcm("front", 2), pcm("hw", 8), pcm("plughw", 8)];
        assert_eq!(listed.each_ref().map(|i| best(i, &listed)), [false, true, false]);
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
    fn a_driver_that_cannot_be_read_while_one_plays_is_as_it_was_read_before() {
        let card = Device {
            key: DeviceKey::new("umc404hd 192k"),
            name: "UMC404HD 192k".into(),
            card: None,
            computer: false,
            drivers: Vec::new(),
            controller: None,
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
            Some((driver.channels(Side::Outputs), driver.channels(Side::Inputs)))
        };
        assert_eq!(asked(&listed(0)), None, "never read");
        assert_eq!(asked(&listed(4)), Some((4, 4)));
        assert_eq!(asked(&listed(0)), Some((4, 4)), "it plays, or another does");
        assert_eq!(asked(&listed(4)[2..]), None, "no longer installed");
    }
}

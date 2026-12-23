//! The devices plugged in, as the rig sees them: a sound card and the controller that comes with
//! it are one device.

use super::matching::{comes_with, driver_of, same_card, words_shared};
use crate::dev_startup;
use prisme_audio_io::{asio_drivers, base_device_name, list_devices, Backend, DeviceInfo, DeviceKind};
use prisme_rig::{Controller, Device, DeviceKey, Driver, Handle, Rig};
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

/// The devices plugged in now, `controllers` the controllers among them, those `rig` asks other
/// drivers for reached through them too, and those of DJs through their maker's before any other.
pub fn discover(controllers: &[Plugged], rig: &Rig) -> Vec<Device> {
    let (mut devices, makers) = match dev_startup::fake_devices() {
        Some(fake) => (fake, Vec::new()),
        None => (cards(), asio_drivers()),
    };
    for plugged in controllers {
        match devices.iter_mut().find(|d| d.controller.is_none() && comes_with(&plugged.ports, &d.name)) {
            Some(device) => device.controller = Some(plugged.controller.clone()),
            None => devices.push(Device {
                key: DeviceKey::new(base_device_name(&plugged.controller.port)),
                name: plugged.controller.model.clone(),
                drivers: Vec::new(),
                controller: Some(plugged.controller.clone()),
                is_default: false,
                built_in: false,
            }),
        }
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
            None if !device.is_default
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
    for info in listed(Backend::SYSTEM) {
        if info.channels == 0 {
            continue;
        }
        let key = DeviceKey::new(base_device_name(&info.card.name));
        let device = found.entry(key.clone()).or_insert_with(|| Device {
            key,
            name: info.card.name.clone(),
            drivers: Vec::new(),
            controller: None,
            is_default: false,
            built_in: info.card.built_in,
        });
        add_side(device, &info);
    }
    let mut devices: Vec<Device> = found.into_values().collect();
    for device in &mut devices {
        device.is_default = false;
    }
    devices.extend(system_default());
    devices
}

/// What the system plays on by default, whatever it is: a device of its own, that the audio
/// follows as it changes (a headset connected takes the sound), and that is no card.
fn system_default() -> Option<Device> {
    let default = listed(Backend::SYSTEM)
        .into_iter()
        .find(|info| info.kind == DeviceKind::Output && info.is_default && info.channels > 0)?;
    Some(Device {
        key: DeviceKey::new(SYSTEM_DEFAULT),
        name: default.name,
        drivers: vec![Driver {
            backend: Backend::SYSTEM,
            output: None,
            input: None,
            outputs: default.channels,
            inputs: 0,
            sample_rate: default.sample_rate,
            buffer_range: default.buffer_range,
        }],
        controller: None,
        is_default: true,
        built_in: false,
    })
}

/// The key of what the system plays on by default.
pub const SYSTEM_DEFAULT: &str = "system:default";

/// The side `info` is of its card, on its driver: where it has more channels, or is the system's
/// default, it takes the place of the one found before.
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
    let handle = Handle { id: info.id.clone(), name: info.name.clone() };
    match info.kind {
        DeviceKind::Output if info.is_default || info.channels > driver.outputs && !device.is_default => {
            driver.output = Some(handle);
            driver.outputs = info.channels;
            driver.sample_rate = info.sample_rate;
            driver.buffer_range = info.buffer_range;
            device.is_default |= info.is_default;
        }
        DeviceKind::Input if info.is_default || info.channels > driver.inputs => {
            driver.input = Some(handle);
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
        is_default: false,
        built_in: false,
    };
    for info in listed.iter().filter(|i| likeness(i) == nearest && i.channels > 0) {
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
    for info in listed(backend).iter().filter(|i| i.channels > 0) {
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
            is_default: false,
            built_in: false,
        });
        add_side(device, info);
        device.is_default = false;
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
            card: Card { id: name.into(), name: name.into(), built_in: false },
            kind,
            backend: Backend::Asio,
            channels,
            sample_rate: 48_000,
            buffer_range: None,
            is_default: false,
        }
    }

    #[test]
    fn a_driver_that_cannot_be_read_while_one_plays_is_as_it_was_read_before() {
        let card = Device {
            key: DeviceKey::new("umc404hd 192k"),
            name: "UMC404HD 192k".into(),
            drivers: Vec::new(),
            controller: None,
            is_default: false,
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

//! Development helpers driven by environment variables, so that the application can be
//! started in a known state without clicking:
//!
//! * `PRISME_DECK1` / `PRISME_DECK2`: audio file to load on the deck at startup;
//! * `PRISME_SIMULATE=1`: start with the simulated turntable on deck 1;
//! * `PRISME_MASTER_GAIN`: initial master gain (e.g. 0.2 to test quietly);
//! * `PRISME_DATA_DIR`: folder of the settings and the library, instead of the user's;
//! * `PRISME_MUSIC_DIR`: music folder, instead of the user's;
//! * `PRISME_FAKE_DEVICES`: devices in place of those plugged in, to try the connections without the
//!   hardware: `flx4`, `ddj400`, `dv1` (no sound card), `unknown` (a controller Prisme does not know), `umc`, `asio` (ten in and out), separated by
//!   commas, with a computer's own `speakers` and `cable` (a virtual one), or `computer` for what this
//!   one really plays on and listens to by itself. The controllers plugged in are left alone. Each
//!   plays on the system's default output and listens to its default input, or to those whose names
//!   begin as said: `flx4=CABLE In`, `umc=CABLE In|CABLE Out`.

use crate::library_service::LibraryService;
use crate::rig::discovery::{self, Plugged};
use crate::state::AppState;
use crate::{controller_profiles, track_loading};
use prisme_audio_io::{system_devices, Backend, DeviceKind};
use prisme_engine::MAX_DECKS;
use prisme_rig::{Access, Device, DeviceKey, Driver, Handle, Stream};
use std::path::PathBuf;
use tauri::AppHandle;
use tracing::warn;

/// Settings override requested by the environment.
pub fn simulate_requested() -> bool {
    std::env::var("PRISME_SIMULATE").is_ok_and(|v| v == "1")
}

/// Loads the tracks requested by the environment (before the audio starts, so that
/// `AppState::restore` hands them to the engine).
pub fn preload_tracks(app: &AppHandle, state: &AppState, library: &LibraryService) {
    for deck in 0..MAX_DECKS {
        let Ok(path) = std::env::var(format!("PRISME_DECK{}", deck + 1)) else {
            continue;
        };
        if let Err(e) = track_loading::preload(app, state, library, deck, PathBuf::from(path)) {
            warn!("PRISME_DECK{}: {e}", deck + 1);
        }
    }
}

/// Data folder requested by the environment.
pub fn data_dir() -> Option<PathBuf> {
    std::env::var_os("PRISME_DATA_DIR").map(PathBuf::from)
}

/// Music folder requested by the environment.
pub fn music_dir() -> Option<PathBuf> {
    std::env::var_os("PRISME_MUSIC_DIR").map(PathBuf::from)
}

/// Master gain requested by the environment.
pub fn master_gain() -> Option<f32> {
    std::env::var("PRISME_MASTER_GAIN").ok().and_then(|v| v.parse().ok())
}

/// The devices the environment asks for in place of those plugged in (see the head of this file).
pub fn fake_devices() -> Option<Vec<Device>> {
    let wanted = std::env::var("PRISME_FAKE_DEVICES").ok()?;
    let present = |kind: DeviceKind, name: &str| {
        let mut present = system_devices().into_iter().filter(|p| p.kind == kind);
        let found = present.find(|p| p.device.name.starts_with(name))?.device;
        Some(Handle { id: found.id, name: found.name })
    };
    // with no handle, what the system plays on by default is opened in their place
    let device = |name: &str, backend: Backend, [outputs, inputs]: [u16; 2], on: Option<&str>| {
        let mut on = on.into_iter().flat_map(|on| on.split('|'));
        let mut stream = |kind: DeviceKind, channels: u16| {
            let handle = on.next().and_then(|name| present(kind, name));
            (channels > 0).then(|| Stream { handle, name: name.to_owned(), channels }).into_iter().collect()
        };
        let driver = Driver {
            backend,
            outputs: stream(DeviceKind::Output, outputs),
            inputs: stream(DeviceKind::Input, inputs),
            sample_rate: 48_000,
            buffer_range: None,
        };
        let silent = outputs + inputs == 0;
        Device {
            key: DeviceKey::new(name.to_lowercase()),
            name: name.to_owned(),
            card: None,
            computer: false,
            drivers: if silent { Vec::new() } else { vec![driver] },
            controller: None,
        }
    };
    let controller = |device: Device| {
        let model = controller_profiles::of(&device.name);
        let plugged = model.map(|m| Plugged::of(&m, device.key.clone(), Some(&device.name), Access::Open));
        Device { controller: plugged.map(|p| p.controller), ..device }
    };
    let unknown = |name: &str| {
        let plugged = Plugged::unknown(DeviceKey::new(name.to_lowercase()), name, Access::Open, 0);
        Device { controller: Some(plugged.controller), ..device(name, Backend::SYSTEM, [0, 0], None) }
    };
    let of_the_computer = |name: &str, card: &str, channels: [u16; 2], on: Option<&str>| {
        let device = device(name, Backend::SYSTEM, channels, on);
        Device { computer: true, card: Some(card.to_owned()), ..device }
    };
    let fake = |name: &str, on: Option<&str>| match name {
        "flx4" => vec![controller(device("DDJ-FLX4", Backend::SYSTEM, [4, 2], on))],
        "ddj400" => vec![controller(device("DDJ-400", Backend::SYSTEM, [4, 2], on))],
        "dv1" => vec![controller(device("CMD DV-1", Backend::SYSTEM, [0, 0], None))],
        "unknown" => vec![unknown("MIDI controller")],
        "umc" => vec![device("UMC404HD 192k", Backend::SYSTEM, [4, 4], on)],
        "asio" => vec![device("Big interface", Backend::Asio, [10, 10], on)],
        "speakers" => vec![of_the_computer("Speakers", "Realtek(R) Audio", [2, 0], on)],
        "cable" => vec![
            of_the_computer("CABLE Input", "VB-Audio Virtual Cable", [2, 0], on),
            of_the_computer("CABLE Output", "VB-Audio Virtual Cable", [0, 2], None),
        ],
        "computer" => discovery::of_the_computer(),
        _ => Vec::new(),
    };
    let devices = wanted.split(',').flat_map(|name| match name.trim().split_once('=') {
        Some((name, output)) => fake(name, Some(output)),
        None => fake(name.trim(), None),
    });
    Some(devices.collect())
}

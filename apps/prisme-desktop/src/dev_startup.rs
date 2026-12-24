//! Development helpers driven by environment variables, so that the application can be
//! started in a known state without clicking:
//!
//! * `PRISME_DECK1` / `PRISME_DECK2`: audio file to load on the deck at startup;
//! * `PRISME_SIMULATE=1`: start with the simulated turntable on deck 1;
//! * `PRISME_MASTER_GAIN`: initial master gain (e.g. 0.2 to test quietly);
//! * `PRISME_DATA_DIR`: folder of the settings and the library, instead of the user's;
//! * `PRISME_MUSIC_DIR`: music folder, instead of the user's;
//! * `PRISME_FAKE_DEVICES`: devices in place of the system's, to try the connections without the
//!   hardware: `flx4`, `ddj400`, `dv1` (no sound card), `umc`, `asio` (ten in and out),
//!   `computer`, separated by commas. The controllers plugged in are left alone.

use crate::library_service::LibraryService;
use crate::rig::discovery::Plugged;
use crate::state::AppState;
use crate::{controller_profiles, track_loading};
use prisme_audio_io::Backend;
use prisme_engine::MAX_DECKS;
use prisme_rig::{Device, DeviceKey, Driver};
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

/// The devices the environment asks for in place of the system's (see the head of this file).
pub fn fake_devices() -> Option<Vec<Device>> {
    let wanted = std::env::var("PRISME_FAKE_DEVICES").ok()?;
    let device = |name: &str, drivers: Vec<Driver>| Device {
        key: DeviceKey::new(name.to_lowercase()),
        name: name.to_owned(),
        drivers,
        controller: None,
        computer: false,
        built_in: false,
    };
    // with no handle, what the system plays on by default is opened in their place
    let card = |name: &str, backend: Backend, outputs: u16, inputs: u16| {
        let driver = Driver {
            backend,
            output: None,
            input: None,
            outputs,
            inputs,
            sample_rate: 48_000,
            buffer_range: None,
        };
        device(name, vec![driver])
    };
    let controller = |device: Device| {
        let model = controller_profiles::of(&device.name)?;
        let controller = Plugged::of(&model, Some(&device.name), true).controller;
        Some(Device { controller: Some(controller), ..device })
    };
    let devices = wanted
        .split(',')
        .filter_map(|name| match name.trim() {
            "flx4" => controller(card("DDJ-FLX4", Backend::SYSTEM, 4, 2)),
            "ddj400" => controller(card("DDJ-400", Backend::SYSTEM, 4, 2)),
            "dv1" => controller(device("CMD DV-1", Vec::new())),
            "umc" => Some(card("UMC404HD 192k", Backend::SYSTEM, 4, 4)),
            "asio" => Some(card("Big interface", Backend::Asio, 10, 10)),
            "computer" => {
                Some(Device { computer: true, built_in: true, ..card("Computer", Backend::SYSTEM, 2, 0) })
            }
            _ => None,
        })
        .collect();
    Some(devices)
}

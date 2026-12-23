//! Development helpers driven by environment variables, so that the application can be
//! started in a known state without clicking:
//!
//! * `PRISME_DECK1` / `PRISME_DECK2`: audio file to load on the deck at startup;
//! * `PRISME_SIMULATE=1`: start with the simulated turntable on deck 1;
//! * `PRISME_MASTER_GAIN`: initial master gain (e.g. 0.2 to test quietly);
//! * `PRISME_DATA_DIR`: folder of the settings and the library, instead of the user's;
//! * `PRISME_MUSIC_DIR`: music folder, instead of the user's;
//! * `PRISME_FAKE_DEVICES`: devices in place of the system's, to try the connections without the
//!   hardware: `flx4`, `ddj400`, `umc`, `asio` (ten in and out), `speakers`, separated by commas.

use crate::library_service::LibraryService;
use crate::state::AppState;
use crate::track_loading;
use prisme_audio_io::Backend;
use prisme_engine::MAX_DECKS;
use prisme_rig::{Controller, Device, DeviceKey, Driver, Handle};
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
    let driver = |backend: Backend, outputs: u16, inputs: u16| {
        let handle =
            |side: &str| Handle { id: format!("{backend}-{side}"), name: format!("{backend} {side}") };
        Driver {
            backend,
            output: (outputs > 0).then(|| handle("out")),
            input: (inputs > 0).then(|| handle("in")),
            outputs,
            inputs,
            sample_rate: 48_000,
            buffer_range: None,
        }
    };
    let device =
        |name: &str, drivers: Vec<Driver>, controller: Option<(&str, bool)>, is_default: bool| Device {
            key: DeviceKey::new(name.to_lowercase()),
            name: name.to_owned(),
            drivers,
            controller: controller.map(|(model, mixes_in_software)| Controller {
                port: name.to_owned(),
                model: model.to_owned(),
                mixes_in_software,
            }),
            is_default,
        };
    let devices = wanted
        .split(',')
        .filter_map(|name| match name.trim() {
            "flx4" => Some(device(
                "DDJ-FLX4",
                vec![driver(Backend::SYSTEM, 4, 0)],
                Some(("Pioneer DDJ-FLX4", true)),
                false,
            )),
            "ddj400" => Some(device(
                "DDJ-400",
                vec![driver(Backend::SYSTEM, 4, 0)],
                Some(("Pioneer DDJ-400", false)),
                false,
            )),
            "umc" => Some(device("UMC404HD 192k", vec![driver(Backend::SYSTEM, 4, 4)], None, false)),
            "asio" => Some(device("Big interface", vec![driver(Backend::Asio, 10, 10)], None, false)),
            "speakers" => Some(device("Speakers", vec![driver(Backend::SYSTEM, 2, 0)], None, true)),
            _ => None,
        })
        .collect();
    Some(devices)
}

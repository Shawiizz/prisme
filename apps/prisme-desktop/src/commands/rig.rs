//! The connections: the cables laid and cut, the devices they set up.

use crate::commands::audio::apply_rig;
use crate::commands::blocking;
use crate::controllers::Controllers;
use crate::dto::{BufferSizeDto, DeviceSettingsDto, DriverChoiceDto, DriverDevice};
use crate::error::{AppError, AppResult};
use crate::rig::discovery::{driver_devices, drivers_of};
use crate::rig::view;
use crate::state::{lock, AppState};
use prisme_audio_io::Backend;
use prisme_rig::{Cable, Cabled, DeviceKey, Known, Position, Refusal, Side, Sink, Source};
use tauri::{AppHandle, Manager, State};

fn refused(refusal: Refusal) -> AppError {
    AppError::Other(
        match refusal {
            Refusal::Incompatible => "these two cannot be joined",
            Refusal::NoDeck => "there is no such deck",
            Refusal::NeedsAPair => "a pair of channels is needed, not one",
        }
        .into(),
    )
}

/// Edits the rig, then puts the controllers and the audio as it says: off the commands' threads, a
/// USB card may wait for the DJ to let Prisme open it.
async fn edited<R: Send + 'static>(
    app: AppHandle,
    edit: impl FnOnce(&AppState) -> R + Send + 'static,
) -> AppResult<R> {
    blocking(move || {
        let state = app.state::<AppState>();
        let edited = edit(&state);
        app.state::<Controllers>().follow_cables(&app, &state);
        apply_rig(&state)?;
        Ok(edited)
    })
    .await
}

#[tauri::command]
pub async fn rig_connect(app: AppHandle, from: Source, to: Sink) -> AppResult<()> {
    let controller = match &from {
        Source::Control { controller, .. } => Some(controller.clone()),
        _ => None,
    };
    let laid = edited(app.clone(), move |state| {
        let decks = state.decks_in_use();
        state.edit_rig(|rig| rig.connect(from, to, decks))
    });
    laid.await?.map_err(refused)?;
    take_up(app, controller).await
}

/// Puts the controller just cabled in use, if the DJ had turned it off.
async fn take_up(app: AppHandle, controller: Option<DeviceKey>) -> AppResult<()> {
    let Some(controller) = controller else { return Ok(()) };
    blocking(move || {
        app.state::<Controllers>().take_up_cabled(&app, &controller);
        Ok(())
    })
    .await
}

/// Lays the usual cables the controller of `device` has not yet.
#[tauri::command]
pub async fn rig_cable(app: AppHandle, device: DeviceKey) -> AppResult<()> {
    let controller = edited(app.clone(), move |state| {
        let (devices, decks) = (state.rig_devices(), state.decks_in_use());
        let device = devices.iter().find(|d| d.key == device)?;
        state.edit_rig(|rig| {
            let cables = rig.usual_cables(device, &devices, decks);
            rig.cables.extend(cables);
        });
        device.controller.as_ref().map(|c| c.key.clone())
    });
    let controller = controller.await?;
    take_up(app, controller).await
}

#[tauri::command]
pub async fn rig_disconnect(app: AppHandle, from: Source, to: Sink) -> AppResult<()> {
    edited(app, move |state| state.edit_rig(|rig| rig.disconnect(&from, &to))).await
}

#[tauri::command]
pub async fn rig_cut(app: AppHandle, cables: Vec<Cable>) -> AppResult<()> {
    edited(app, move |state| state.edit_rig(|rig| rig.cut(&cables))).await
}

/// The controllers given their usual cables since the DJ was last told.
#[tauri::command]
pub fn controllers_cabled(state: State<'_, AppState>) -> Vec<Cabled> {
    std::mem::take(&mut lock(&state.cabled))
}

/// Puts the simulated record on the schematic, or takes it off, its cable cut.
#[tauri::command]
pub async fn rig_simulate(app: AppHandle, shown: bool) -> AppResult<()> {
    edited(app, move |state| {
        state.edit_rig(|rig| {
            rig.simulated = shown;
            if !shown {
                rig.cables.retain(|c| c.from != Source::Simulated);
            }
        })
    })
    .await
}

/// The devices only their driver knows (ASIO, JACK), of no sound card of the system. Off the
/// window's thread: the drivers are loaded to be asked.
#[tauri::command]
pub async fn rig_driver_devices() -> AppResult<Vec<DriverDevice>> {
    blocking(|| {
        let devices = driver_devices().into_iter();
        Ok(devices.map(|(d, backend)| DriverDevice { key: d.key, name: d.name, backend }).collect())
    })
    .await
}

/// Puts a device only its driver knows on the schematic, for the DJ to cable.
#[tauri::command]
pub async fn rig_add_driver(app: AppHandle, device: DriverDevice) -> AppResult<()> {
    edited(app, move |state| {
        let DriverDevice { key, name, backend } = device;
        state.edit_rig(|rig| {
            rig.set_driver(&key, Some(backend));
            rig.know(Known { key, name, card: None, computer: false, controller: None });
        });
    })
    .await
}

/// Forgets a device: its cables, its setup, its name.
#[tauri::command]
pub async fn rig_forget(app: AppHandle, device: DeviceKey) -> AppResult<()> {
    edited(app, move |state| {
        state.edit_rig(|rig| {
            rig.forget(&device);
            view::forget_places(rig, &device);
        })
    })
    .await
}

/// Puts the nodes of the schematic back in their places.
#[tauri::command(async)]
pub fn rig_tidy(state: State<'_, AppState>) {
    state.edit_rig(|rig| rig.layout.clear());
}

/// Where the DJ put a node of the schematic.
#[tauri::command(async)]
pub fn rig_move(state: State<'_, AppState>, node: String, x: f32, y: f32) {
    state.edit_rig(|rig| rig.layout.insert(node, Position { x, y }));
}

/// What the settings of `device` offer, with the drivers it is known by: they show at once, before its
/// others are looked for ([`rig_device_drivers`]).
#[tauri::command]
pub async fn rig_device(app: AppHandle, device: DeviceKey) -> AppResult<DeviceSettingsDto> {
    blocking(move || {
        let state = app.state::<AppState>();
        let devices = state.rig_devices_known();
        let rig = state.rig();
        let known = rig.known.iter().find(|k| k.key == device).map(|k| k.away().title().to_owned());
        let found = devices.iter().find(|d| d.key == device);
        let (name, present, controller) = match found {
            Some(d) => (d.title().to_owned(), true, d.controller.clone()),
            None => (known.ok_or_else(|| AppError::Other("no such device".into()))?, false, None),
        };
        let drivers = found.map(|d| d.drivers.clone()).unwrap_or_default();
        let setup = rig.setup_of(&device);
        let chosen = setup.driver.and_then(|b| drivers.iter().find(|d| d.backend == b));
        let used = chosen.or(drivers.first());
        Ok(DeviceSettingsDto {
            key: device,
            name,
            present,
            controller,
            driver: used.map(|d| d.backend),
            buffer_sizes: used
                .map_or_else(Vec::new, |d| BufferSizeDto::offered(d.buffer_range, d.sample_rate)),
            buffer_frames: setup.buffer_frames,
            sample_rate: used.map_or(0, |d| d.sample_rate),
            outputs: used.map_or(0, |d| d.channels(Side::Outputs)),
            inputs: used.map_or(0, |d| d.channels(Side::Inputs)),
            drivers: drivers.iter().map(DriverChoiceDto::of).collect(),
        })
    })
    .await
}

/// Every driver `device` can be reached through. Off the window's thread: one of its own is loaded to
/// be asked, which may take a while.
#[tauri::command]
pub async fn rig_device_drivers(app: AppHandle, device: DeviceKey) -> AppResult<Vec<DriverChoiceDto>> {
    blocking(move || {
        let devices = app.state::<AppState>().rig_devices_known();
        let drivers = devices.iter().find(|d| d.key == device).map(drivers_of).unwrap_or_default();
        Ok(drivers.iter().map(DriverChoiceDto::of).collect())
    })
    .await
}

/// The driver a device is reached through.
#[tauri::command]
pub async fn rig_set_driver(app: AppHandle, device: DeviceKey, driver: Backend) -> AppResult<()> {
    edited(app, move |state| state.edit_rig(|rig| rig.set_driver(&device, Some(driver)))).await
}

/// The period asked of a device's driver, in frames, or its own.
#[tauri::command]
pub async fn rig_set_buffer(app: AppHandle, device: DeviceKey, frames: Option<u32>) -> AppResult<()> {
    edited(app, move |state| state.edit_rig(|rig| rig.set_buffer(&device, frames))).await
}

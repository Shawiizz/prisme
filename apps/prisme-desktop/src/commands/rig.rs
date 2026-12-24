//! The connections: the cables the DJ lays, the devices they set up.

use crate::commands::audio::apply_rig;
use crate::commands::blocking;
use crate::dto::{BufferSizeDto, DeviceSettingsDto, DriverChoiceDto, DriverDevice, MixingDto};
use crate::error::{AppError, AppResult};
use crate::rig::discovery::{driver_devices, drivers_of};
use crate::rig::view;
use crate::state::{lock, AppState};
use prisme_audio_io::Backend;
use prisme_rig::{DeviceKey, Known, Position, Refusal, Rig, Shown, Sink, Source, Style};
use std::mem::take;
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

/// Edits the rig, then puts the audio as it says: off the commands' threads, a USB card may wait
/// for the DJ to let Prisme open it.
async fn edited<R: Send + 'static>(
    app: AppHandle,
    edit: impl FnOnce(&AppState) -> R + Send + 'static,
) -> AppResult<R> {
    blocking(move || {
        let state = app.state::<AppState>();
        let edited = edit(&state);
        apply_rig(&state)?;
        Ok(edited)
    })
    .await
}

#[tauri::command]
pub async fn rig_connect(app: AppHandle, from: Source, to: Sink) -> AppResult<()> {
    edited(app, move |state| state.edit_rig(|rig, _, ctx| rig.connect(from, to, ctx.decks)))
        .await?
        .map_err(refused)
}

#[tauri::command]
pub async fn rig_disconnect(app: AppHandle, from: Source, to: Sink) -> AppResult<()> {
    edited(app, move |state| state.edit_rig(|rig, _, _| rig.disconnect(&from, &to))).await
}

/// Puts `item` on the schematic.
#[tauri::command(async)]
pub fn rig_show(state: State<'_, AppState>, item: Shown) {
    state.edit_rig(|rig, _, _| rig.show(item));
}

/// Takes `item` off the schematic, its cables cut.
#[tauri::command]
pub async fn rig_hide(app: AppHandle, item: Shown) -> AppResult<()> {
    edited(app, move |state| state.edit_rig(|rig, _, _| rig.hide(item))).await
}

/// Puts a device plugged in on the schematic, cabled if it is made for DJs.
#[tauri::command]
pub async fn rig_add(app: AppHandle, device: DeviceKey) -> AppResult<()> {
    edited(app, move |state| {
        state.edit_rig(|rig, devices, ctx| {
            rig.reveal(&device);
            if let Some(device) = devices.iter().find(|d| d.key == device).filter(|d| rig.is_for_djs(d)) {
                rig.adopt(device, devices, ctx);
            }
        })
    })
    .await
}

/// The decks heard through Prisme's mixer, or each on outputs of its own.
#[tauri::command]
pub async fn rig_set_mixing(app: AppHandle, mixing: MixingDto) -> AppResult<()> {
    let style = match mixing {
        MixingDto::Software => Style::Software,
        MixingDto::External => Style::External,
        MixingDto::Both => return Err(AppError::Other("the decks are heard one way or the other".into())),
    };
    edited(app, move |state| state.edit_rig(|rig, devices, ctx| rig.set_style(style, devices, ctx))).await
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
        state.edit_rig(|rig, _, _| {
            rig.set_driver(&device.key, Some(device.backend));
            rig.reveal(&device.key);
            rig.know(Known { key: device.key, name: device.name, all_in_one: false });
        });
    })
    .await
}

/// Brings in a device plugged in, for what it was offered for: the sound, or the inputs of the
/// decks.
#[tauri::command]
pub async fn rig_adopt(app: AppHandle, device: DeviceKey) -> AppResult<()> {
    let found = edited(app, move |state| {
        state.edit_rig(|rig, devices, ctx| {
            let device = devices.iter().find(|d| d.key == device)?;
            rig.adopt(device, devices, ctx);
            Some(())
        })
    })
    .await?;
    found.ok_or_else(|| AppError::Other("no such device".into()))
}

/// Forgets a device: its cables, its setup, its name.
#[tauri::command]
pub async fn rig_forget(app: AppHandle, device: DeviceKey) -> AppResult<()> {
    edited(app, move |state| {
        state.edit_rig(|rig, devices, ctx| {
            rig.forget(&device);
            view::forget_places(rig, &device);
            rig.autowire(devices, ctx);
        })
    })
    .await
}

/// Leaves a device plugged in out of the wiring laid by itself.
#[tauri::command]
pub async fn rig_decline(app: AppHandle, device: DeviceKey) -> AppResult<()> {
    edited(app, move |state| {
        state.edit_rig(|rig, devices, ctx| {
            rig.decline(&device);
            rig.autowire(devices, ctx);
        })
    })
    .await
}

/// Cuts every cable and lays them again by themselves.
#[tauri::command]
pub async fn rig_reset(app: AppHandle) -> AppResult<()> {
    edited(app, |state| {
        state.edit_rig(|rig, devices, ctx| {
            *rig = Rig { setups: take(&mut rig.setups), known: take(&mut rig.known), ..Rig::default() };
            rig.autowire(devices, ctx);
        })
    })
    .await
}

/// Where the DJ put a node of the schematic.
#[tauri::command(async)]
pub fn rig_move(state: State<'_, AppState>, node: String, x: f32, y: f32) {
    state.edit_rig(|rig, _, _| {
        rig.layout.insert(node, Position { x, y });
    });
}

/// What the settings of `device` offer: its drivers, its periods. Off the window's thread: a
/// driver may take a moment to list.
#[tauri::command]
pub async fn rig_device(app: AppHandle, device: DeviceKey) -> AppResult<DeviceSettingsDto> {
    blocking(move || {
        let state = app.state::<AppState>();
        let devices = state.rig_devices();
        let rig = state.rig();
        let known = rig.known.iter().find(|k| k.key == device).map(|k| k.name.clone());
        let found = devices.iter().find(|d| d.key == device);
        let (name, present, controller) = match found {
            Some(d) => (d.title().to_owned(), true, d.controller.clone()),
            None => (known.ok_or_else(|| AppError::Other("no such device".into()))?, false, None),
        };
        let drivers = found.map(drivers_of).unwrap_or_default();
        let setup = rig.setup_of(&device);
        let plan = state.rig_plan();
        let planned = plan.outputs.iter().chain(&plan.inputs).find(|e| e.device == device);
        let backend = setup.driver.or(planned.map(|e| e.driver.backend));
        let used = backend.and_then(|b| drivers.iter().find(|d| d.backend == b)).or_else(|| drivers.first());
        Ok(DeviceSettingsDto {
            key: device,
            name,
            present,
            controller,
            driver: setup.driver,
            in_use: used.map(|d| d.backend),
            buffer_sizes: used
                .map_or_else(Vec::new, |d| BufferSizeDto::offered(d.buffer_range, d.sample_rate)),
            buffer_frames: setup.buffer_frames,
            sample_rate: used.map_or(0, |d| d.sample_rate),
            outputs: used.map_or(0, |d| usize::from(d.outputs)),
            inputs: used.map_or(0, |d| usize::from(d.inputs)),
            drivers: drivers
                .iter()
                .map(|d| DriverChoiceDto { backend: d.backend, outputs: d.outputs, inputs: d.inputs })
                .collect(),
        })
    })
    .await
}

/// The driver a device is reached through: the best, or `driver`.
#[tauri::command]
pub async fn rig_set_driver(app: AppHandle, device: DeviceKey, driver: Option<Backend>) -> AppResult<()> {
    edited(app, move |state| {
        lock(&state.refused).drivers.remove(&device);
        state.edit_rig(|rig, _, _| rig.set_driver(&device, driver));
    })
    .await
}

/// The period asked of a device's driver, in frames, or its own.
#[tauri::command]
pub async fn rig_set_buffer(app: AppHandle, device: DeviceKey, frames: Option<u32>) -> AppResult<()> {
    edited(app, move |state| state.edit_rig(|rig, _, _| rig.set_buffer(&device, frames))).await
}

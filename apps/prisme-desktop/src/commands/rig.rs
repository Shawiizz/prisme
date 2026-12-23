//! The connections: the cables the DJ lays, the devices they set up.

use crate::commands::blocking;
use crate::dto::{BufferSizeDto, DeviceSettingsDto, DriverChoiceDto, MixingDto, SchematicDto};
use crate::error::{AppError, AppResult};
use crate::rig::discovery::drivers_of;
use crate::state::AppState;
use prisme_audio_io::Backend;
use prisme_rig::{DeviceKey, Position, Refusal, Shown, Sink, Source, Style};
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

/// The schematic of the connections, the cables laid that the devices there are lack.
#[tauri::command(async)]
pub fn rig_view(state: State<'_, AppState>) -> SchematicDto {
    state.rig_autowire();
    state.schematic()
}

#[tauri::command(async)]
pub fn rig_connect(state: State<'_, AppState>, from: Source, to: Sink) -> AppResult<()> {
    state.edit_rig(|rig, _, ctx| rig.connect(from, to, ctx.decks)).map_err(refused)
}

#[tauri::command(async)]
pub fn rig_disconnect(state: State<'_, AppState>, from: Source, to: Sink) {
    state.edit_rig(|rig, _, _| rig.disconnect(&from, &to));
}

/// Puts `item` on the schematic.
#[tauri::command(async)]
pub fn rig_show(state: State<'_, AppState>, item: Shown) {
    state.edit_rig(|rig, _, _| rig.show(item));
}

/// Takes `item` off the schematic, its cables cut.
#[tauri::command(async)]
pub fn rig_hide(state: State<'_, AppState>, item: Shown) {
    state.edit_rig(|rig, _, _| rig.hide(item));
}

/// Puts a device plugged in on the schematic.
#[tauri::command(async)]
pub fn rig_reveal(state: State<'_, AppState>, device: DeviceKey) {
    state.edit_rig(|rig, _, _| rig.reveal(&device));
}

/// The decks heard through Prisme's mixer, or each on outputs of its own.
#[tauri::command(async)]
pub fn rig_set_mixing(state: State<'_, AppState>, mixing: MixingDto) -> AppResult<()> {
    let style = match mixing {
        MixingDto::Software => Style::Software,
        MixingDto::External => Style::External,
        MixingDto::Both => return Err(AppError::Other("the decks are heard one way or the other".into())),
    };
    state.edit_rig(|rig, devices, ctx| rig.set_style(style, devices, ctx));
    Ok(())
}

/// The turntables of the decks on the inputs of `device`.
#[tauri::command(async)]
pub fn rig_turntables(state: State<'_, AppState>, device: DeviceKey) -> AppResult<()> {
    let wired = state.edit_rig(|rig, devices, ctx| {
        let device = devices.iter().find(|d| d.key == device)?;
        rig.show(Shown::Turntables);
        Some(rig.turntables_on(device, ctx))
    });
    match wired {
        Some(true) => Ok(()),
        _ => Err(AppError::Other("this device has no inputs".into())),
    }
}

/// Forgets a device: its cables, its setup, its name.
#[tauri::command(async)]
pub fn rig_forget(state: State<'_, AppState>, device: DeviceKey) {
    state.edit_rig(|rig, _, _| rig.forget(&device));
}

/// Takes a device plugged in back into the wiring laid by itself.
#[tauri::command(async)]
pub fn rig_accept(state: State<'_, AppState>, device: DeviceKey) {
    state.edit_rig(|rig, devices, ctx| {
        rig.accept(&device);
        rig.autowire(devices, ctx);
    });
}

/// Leaves a device plugged in out of the wiring laid by itself.
#[tauri::command(async)]
pub fn rig_decline(state: State<'_, AppState>, device: DeviceKey) {
    state.edit_rig(|rig, _, _| rig.decline(&device));
}

/// Cuts every cable and lays them again by themselves.
#[tauri::command(async)]
pub fn rig_reset(state: State<'_, AppState>) {
    state.edit_rig(|rig, devices, ctx| {
        rig.cables.clear();
        rig.unwired.clear();
        rig.declined.clear();
        rig.layout.clear();
        rig.autowire(devices, ctx);
    });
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
            Some(d) => (d.name.clone(), true, d.controller.clone()),
            None => (known.ok_or_else(|| AppError::Other("no such device".into()))?, false, None),
        };
        let drivers = found.map(drivers_of).unwrap_or_default();
        let setup = rig.setup_of(&device);
        let used =
            setup.driver.and_then(|b| drivers.iter().find(|d| d.backend == b)).or_else(|| drivers.first());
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
#[tauri::command(async)]
pub fn rig_set_driver(state: State<'_, AppState>, device: DeviceKey, driver: Option<Backend>) {
    state.edit_rig(|rig, _, _| rig.set_driver(&device, driver));
}

/// The period asked of a device's driver, in frames, or its own.
#[tauri::command(async)]
pub fn rig_set_buffer(state: State<'_, AppState>, device: DeviceKey, frames: Option<u32>) {
    state.edit_rig(|rig, _, _| rig.set_buffer(&device, frames));
}

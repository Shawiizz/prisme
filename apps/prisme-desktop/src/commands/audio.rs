use crate::audio_host;
use crate::commands::blocking;
use crate::dto::{AudioInfo, AudioSettings, LatencyDto, TimecodeMakerDto};
use crate::error::{AppError, AppResult};
use crate::rig::audio::settings_of;
use crate::state::{lock, AppState, Refused, Section};
use prisme_audio_io::{latency, usb_asks, DeviceRef, StreamSettings};
use prisme_rig::{DeviceKey, Handle, Plan};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager};
use tracing::{error, warn};

#[tauri::command]
pub fn timecode_formats() -> Vec<TimecodeMakerDto> {
    TimecodeMakerDto::of(prisme_timecode::FORMATS)
}

/// How long the connections wait for the DJ to let Prisme open the USB card chosen.
const ANSWER: Duration = Duration::from_secs(120);

/// Puts the audio as the rig says: its cables moved on the devices it runs on, or the audio
/// started on the devices the rig asks for now. A USB card chosen is asked for again, even
/// refused, and the DJ's answer awaited.
pub fn apply_rig(state: &AppState) -> AppResult<()> {
    let _starting = lock(&state.audio_start);
    let plan = state.rig_plan();
    let wanted = settings_of(&plan);
    let running = lock(&state.session)
        .as_ref()
        .filter(|s| !s.device_lost() && !s.engine_failed())
        .map(|s| (s.plan.clone(), s.settings.clone()));
    if let Some((running_plan, settings)) = &running {
        if running_plan.same_devices(&plan) && settings.same_devices(&wanted) {
            state.rewire(plan);
            return Ok(());
        }
    }
    usb_asks::ask_again();
    state.moved(Section::Audio);
    let deadline = Instant::now() + ANSWER;
    loop {
        let answers = usb_asks::answers();
        match start(state, &wanted) {
            Err(AppError::UsbAsked { .. }) if Instant::now() < deadline => {
                usb_asks::wait_for_answer(answers, deadline.saturating_duration_since(Instant::now()));
            }
            // the devices of the rig are not there to open: the defaults play meanwhile
            Err(AppError::DeviceNotFound { .. }) => {
                start(state, &wanted.on_default_devices())?;
                break;
            }
            started => {
                started?;
                break;
            }
        }
    }
    *lock(&state.busy_output) = None;
    state.moved(Section::Audio);
    Ok(())
}

/// Starts the audio again as the rig says, whatever became of it.
#[tauri::command]
pub async fn restart_audio(app: AppHandle) -> AppResult<()> {
    blocking(move || {
        let state = app.state::<AppState>();
        *lock(&state.refused) = Refused::default();
        start_audio(&state, &state.rig_settings()).map(drop)
    })
    .await
}

/// Plugs the inputs of a sound card into the decks: of the one the sound plays on if it has some,
/// else of the best there is. The audio restarts if it must.
pub fn plug_decks(state: &AppState) -> AppResult<()> {
    let plugged = state.edit_rig(|rig, devices, ctx| {
        rig.input_device(devices).is_some_and(|device| rig.plug_decks(device, ctx))
    });
    if !plugged {
        return Err(AppError::NoDeckInput);
    }
    apply_rig(state)
}

/// (Re)starts the audio and restores the decks where they were, playing if they were.
pub fn start_audio(state: &AppState, settings: &AudioSettings) -> AppResult<AudioInfo> {
    let _starting = lock(&state.audio_start);
    start(state, settings)
}

/// Starts the audio with `settings` unless it runs (started by the user meanwhile, on other
/// devices): the watchdog's way to bring it back. `None` if it ran.
pub fn start_audio_unless_running(
    state: &AppState,
    settings: &AudioSettings,
) -> AppResult<Option<AudioInfo>> {
    let _starting = lock(&state.audio_start);
    if lock(&state.session).as_ref().is_some_and(|s| !s.device_lost()) {
        return Ok(None);
    }
    start(state, settings).map(Some)
}

/// Starts the audio with `settings` in place of the session `id`, unless another took its place
/// meanwhile (the user picked other devices): the watchdog's way to restart the audio it judged.
/// `None` if another runs.
pub fn start_audio_instead_of(
    state: &AppState,
    id: u64,
    settings: &AudioSettings,
) -> AppResult<Option<AudioInfo>> {
    let _starting = lock(&state.audio_start);
    if lock(&state.session).as_ref().map(|s| s.id) != Some(id) {
        return Ok(None);
    }
    start(state, settings).map(Some)
}

/// Starts the audio the rig asks for again unless it is what runs (the inputs it was refused
/// were allowed meanwhile); whether it started.
pub fn restart_planned_audio(state: &AppState) -> AppResult<bool> {
    let _starting = lock(&state.audio_start);
    let running = lock(&state.session).as_ref().map(|s| s.settings.clone());
    let wanted = state.rig_settings();
    if running.as_ref() == Some(&wanted) {
        return Ok(false);
    }
    start(state, &wanted).map(|_| true)
}

/// How long the clicks of a latency measurement play.
const LATENCY_MEASURE: Duration = Duration::from_secs(3);

/// The round trip from output `output` to input `input` (from 1, as printed on the card) of
/// `device`, joined by a cable. The audio leaves the devices for the measurement, then starts
/// again where it was.
#[tauri::command]
pub async fn measure_latency(
    app: AppHandle,
    device: DeviceKey,
    output: usize,
    input: usize,
) -> AppResult<LatencyDto> {
    blocking(move || {
        let state = app.state::<AppState>();
        let card = card_alone(&state, &device).ok_or_else(|| AppError::Other("no such device".into()))?;
        let _starting = lock(&state.audio_start);
        let settings =
            lock(&state.session).as_ref().map(|s| s.settings.clone()).unwrap_or_else(|| state.rig_settings());
        let plan = lock(&state.session).as_ref().map(|s| s.plan.clone());
        let plan = plan.unwrap_or_else(|| plan_for(&state, &settings));
        let (_, measured) = restart(&state, &settings, &plan, || {
            latency::measure(&card, output.saturating_sub(1), input.saturating_sub(1), LATENCY_MEASURE)
        })?;
        let measured = measured?;
        Ok(LatencyDto {
            round_trip_ms: measured.round_trip.as_secs_f64() * 1000.0,
            sample_rate: measured.format.sample_rate,
        })
    })
    .await
}

/// `device` both ways, as the rig opens it.
fn card_alone(state: &AppState, device: &DeviceKey) -> Option<StreamSettings> {
    let setup = state.rig().setup_of(device);
    let devices = state.rig_devices();
    let driver = devices.iter().find(|d| d.key == *device)?.driver(setup.driver)?;
    let reached = |handle: &Option<Handle>| {
        handle.as_ref().map(|h| DeviceRef { id: h.id.clone(), name: h.name.clone() })
    };
    Some(StreamSettings {
        backend: driver.backend,
        output_device: reached(&driver.output),
        input_device: reached(&driver.input),
        buffer_frames: setup.buffer_frames,
    })
}

/// Starts the audio with `settings`, the one running stopped. Its devices do not all open: by the
/// system's drivers then, where Prisme chose their makers', else on fewer of them, so that one that
/// refuses does not silence the others.
fn start(state: &AppState, settings: &AudioSettings) -> AppResult<AudioInfo> {
    let mut plans = plan_for(state, settings).fewer().into_iter();
    let whole = plans.next().expect("a plan is the first of its own");
    let refused = match restart(state, settings, &whole, || ()) {
        Err(e) if !e.waits_for_the_dj() => e,
        started => return started.map(|(info, ())| info),
    };
    if state.leave_the_makers_drivers(&whole) {
        warn!("a card is reached by the system's driver, not its maker's: {refused}");
        return start(state, &state.rig_settings());
    }
    for plan in plans {
        let fewer = settings_of(&plan);
        if let Ok((info, ())) = restart(state, &fewer, &plan, || ()) {
            warn!("the audio runs without some of its devices: {refused}");
            lock(&state.refused).together = Some((settings.clone(), plan));
            state.moved(Section::Rig);
            return Ok(info);
        }
    }
    Err(refused)
}

/// The plan the audio of `settings` plays by: the rig's if the devices are those it asks for, else
/// the software mixer on the default devices.
fn plan_for(state: &AppState, settings: &AudioSettings) -> Plan {
    let plan = state.rig_plan();
    if settings.same_devices(&settings_of(&plan)) {
        plan
    } else {
        Plan { decks: state.decks_in_use(), simulated: settings.simulate, ..Plan::default() }
    }
}

/// Starts the audio with `settings` by `plan`, the one running stopped; `between` runs in the
/// meantime, the devices free.
fn restart<T>(
    state: &AppState,
    settings: &AudioSettings,
    plan: &Plan,
    between: impl FnOnce() -> T,
) -> AppResult<(AudioInfo, T)> {
    let places = state.carry_places();
    // the device may not open twice; closed outside the lock, as it waits for the audio thread
    let previous = state.replace_session(None);
    let simulated = previous.as_ref().is_some_and(|s| s.info.simulated);
    drop(previous);
    let between = between();
    if settings.simulate {
        state.simulate_turntable(simulated);
    }
    let timecodes = lock(&state.decks).map(|d| d.timecode);
    let asked = usb_asks::asked();
    let started = audio_host::start(settings, plan, state.decks_in_use(), timecodes);
    if usb_asks::asked() != asked {
        state.moved(Section::Audio);
    }
    let mut session = started?;
    state.share_turntable_records(&session.layout());
    state.restore(&mut session, &places);
    let info = session.info.clone();
    // held from before the session is in place: a recording started on it meanwhile would
    // have its writer, on the live engine, waited for by the resume
    let mut recorder = lock(&state.recorder);
    state.replace_session(Some(session));
    // a recording goes on, in a file of its own
    if let Some(Err(e)) = recorder.as_mut().map(|r| r.resume(state)) {
        error!("recording ended, not resumed: {e}");
        if let Some(recorder) = recorder.take() {
            recorder.stop(state);
        }
    }
    Ok((info, between))
}

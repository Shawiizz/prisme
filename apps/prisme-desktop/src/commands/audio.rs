use crate::audio_host;
use crate::commands::blocking;
use crate::dto::{AudioInfo, AudioSettings, LatencyDto, TimecodeMakerDto};
use crate::error::{AppError, AppResult};
use crate::rig::audio::settings_of;
use crate::state::{lock, AppState, Section};
use prisme_audio_io::{latency, usb_asks, DeviceRef, StreamSettings};
use prisme_rig::{DeviceKey, Plan, Stream};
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
    let running =
        lock(&state.session).as_ref().filter(|s| !s.is_down()).map(|s| (s.plan.clone(), s.settings.clone()));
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
            // the devices of the rig are not there to open: the default one keeps the time meanwhile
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

/// Puts the running audio, if any, on the decks in use: they come and go as it plays, unless the rig
/// asks for other devices, which open again.
pub fn apply_decks(state: &AppState) -> AppResult<()> {
    let _starting = lock(&state.audio_start);
    let running = lock(&state.session).as_ref().map(|s| (s.plan.clone(), s.settings.clone(), s.is_down()));
    let Some((running_plan, running, down)) = running else { return Ok(()) };
    let wired = state.rig_settings();
    let there = running.same_devices(&wired) || audio_host::devices_available(&wired);
    let settings = if there { wired } else { running.clone() };
    let plan = plan_for(state, &settings);
    if !down && running.same_devices(&settings) && running_plan.same_devices(&plan) {
        return state.redeck(plan);
    }
    start(state, &settings).map(drop)
}

/// Starts the audio again as the rig says, whatever became of it.
#[tauri::command]
pub async fn restart_audio(app: AppHandle) -> AppResult<()> {
    blocking(move || {
        let state = app.state::<AppState>();
        *lock(&state.refused) = None;
        start_audio(&state, &state.rig_settings()).map(drop)
    })
    .await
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
    let reached = |side: &[Stream]| {
        let handle = side.first()?.handle.as_ref()?;
        Some(DeviceRef { id: handle.id.clone(), name: handle.name.clone() })
    };
    Some(StreamSettings {
        backend: driver.backend,
        output_device: reached(&driver.outputs),
        input_device: reached(&driver.inputs),
        buffer_frames: setup.buffer_frames,
    })
}

/// Starts the audio with `settings`, the one running stopped; its devices do not all open: on fewer
/// of them, so that one that refuses does not silence the others.
fn start(state: &AppState, settings: &AudioSettings) -> AppResult<AudioInfo> {
    let _restarting = state.restarting();
    let mut plans = plan_for(state, settings).fewer().into_iter();
    let whole = plans.next().expect("a plan is the first of its own");
    let refused = match restart(state, settings, &whole, || ()) {
        Err(e) if !e.waits_for_the_dj() => e,
        started => return started.map(|(info, ())| info),
    };
    for plan in plans {
        let fewer = settings_of(&plan);
        if let Ok((info, ())) = restart(state, &fewer, &plan, || ()) {
            warn!("the audio runs without some of its devices: {refused}");
            *lock(&state.refused) = Some((settings.clone(), plan));
            state.moved(Section::Rig);
            return Ok(info);
        }
    }
    Err(refused)
}

/// The plan the audio of `settings` plays by: the rig's if the devices are those it asks for, else
/// nothing is heard of the decks, which play on the time of the default device.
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::bench::Bench;
    use crate::preferences::DeckCount;
    use prisme_engine::Command;

    #[test]
    fn decks_come_and_go_with_the_audio_running() {
        let bench = Bench::new();
        let state = &bench.state;
        if let Some(session) = lock(&state.session).as_mut() {
            (session.settings, session.plan) = (state.rig_settings(), state.rig_plan());
        }
        bench.load(0, 60.0, None);
        state.send(Command::SetPlaying { deck: 0, playing: true }).unwrap();
        bench.run(1.0);
        lock(&state.decks)[2].cue = true;
        let ran = |state: &AppState| lock(&state.session).as_ref().map(|s| (s.id, s.info.decks));
        let (id, _) = ran(state).unwrap();

        state.update_preferences(|p| p.dj.deck_count = DeckCount::Four);
        apply_decks(state).unwrap();
        bench.run(1.0);
        assert_eq!(ran(state), Some((id, 4)), "the same audio");
        assert_eq!(state.engine_status().unwrap().deck_count, 4);
        assert!(bench.status(2).cue, "as the DJ left it");
        assert!((bench.status(0).position_s - 2.0).abs() < 0.1, "deck A plays on");
        bench.load(2, 60.0, None);
        assert!(bench.status(2).loaded);

        state.update_preferences(|p| p.dj.deck_count = DeckCount::Two);
        apply_decks(state).unwrap();
        bench.run(1.0);
        assert_eq!(ran(state), Some((id, 2)));
        assert_eq!(state.engine_status().unwrap().deck_count, 2);
        assert!((bench.status(0).position_s - 3.0).abs() < 0.1 && bench.status(0).playing);
    }
}

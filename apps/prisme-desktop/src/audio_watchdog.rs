//! Keeps the audio going, with the decks where they were: restarts it when its device
//! comes back after a loss, when the engine failed, or when the driver stopped calling it,
//! moves it to the saved devices once they appear (the audio started on the default ones
//! because the interface was off), follows Windows' default output when it plays on it,
//! starts it when devices appear if there was none, and on the saved devices once the DJ lets
//! Prisme listen to their inputs or open their USB card. A sound card plugged in meanwhile is
//! offered to the DJ.

use crate::audio_host::{devices_available, stream_settings};
use crate::commands::audio::{restart_saved_audio, start_audio_instead_of, start_audio_unless_running};
use crate::dto::{AudioSettings, CardOffer, DeviceChoice};
use crate::input_access;
use crate::state::{lock, AppState};
use prisme_audio_io::{
    default_output, output_opens, system_devices, usb_asks, Backend, Card, DeviceKind, DeviceRef, Present,
};
use std::collections::VecDeque;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};
use tracing::{error, info, warn};

const CHECK: Duration = Duration::from_millis(500);
const RETRY: Duration = Duration::from_secs(2);
/// A lost device is tried again at once, then this often for a few times (a Bluetooth
/// headset or an interface back within a second), then every `RETRY`.
const QUICK_RETRY: Duration = Duration::from_millis(200);
const QUICK_RETRIES: usize = 5;
/// More engine failures than this within the window are not restarted: the failure
/// would only come back.
const MAX_RESTARTS: usize = 3;
const RESTART_WINDOW: Duration = Duration::from_secs(60);
/// Looks for the saved devices after the system's devices changed.
const LOOKS_AFTER_A_CHANGE: u32 = 5;
/// Sent with a [`CardOffer`] when a sound card is plugged in.
pub const CARD_PLUGGED_EVENT: &str = "card-plugged";

pub fn start(app: AppHandle) {
    std::thread::Builder::new()
        .name("prisme-audio-watchdog".into())
        .spawn(move || {
            let state = app.state::<AppState>();
            let mut restarts = Restarts::default();
            let mut last_periods = None;
            let mut last_look = Instant::now();
            let mut devices: Option<Vec<Present>> = None;
            let mut looks_left = 0;
            // no audio since the last check: tried at once, then when devices change
            let mut silent = false;
            let mut default_output = default_output();
            // the system's devices at the last look, while the audio runs
            let mut plugged: Option<Vec<Present>> = None;
            let mut answers = usb_asks::answers();
            loop {
                let seen = answers;
                answers = usb_asks::wait_for_answer(seen, CHECK);
                // a USB card let open (or refused): the saved devices are looked for again now
                let answered = answers != seen;
                if answered {
                    devices = None;
                }
                if input_access::newly_allowed() {
                    take_the_inputs(&state);
                    last_periods = None;
                }
                let session = lock(&state.session).as_ref().map(|s| {
                    (
                        s.id,
                        s.device_lost(),
                        s.engine_failed(),
                        s.periods(),
                        s.settings.clone(),
                        s.output.clone(),
                    )
                });
                let Some((id, lost, failed, periods, settings, device)) = session else {
                    last_periods = None;
                    if !silent {
                        silent = true;
                        devices = None;
                    }
                    if answered || last_look.elapsed() >= RETRY {
                        last_look = Instant::now();
                        start_when_devices_change(&state, &mut devices);
                    }
                    continue;
                };
                silent = false;
                if lost {
                    info!("audio device lost, waiting for it to come back");
                    recover(&state, &settings);
                    last_periods = None;
                    continue;
                }
                if answered || last_look.elapsed() >= RETRY {
                    last_look = Instant::now();
                    let now = system_devices();
                    let before = plugged.replace(now.clone());
                    let fresh = before.as_deref().map(|before| cards_plugged(before, &now, &device));
                    if put_back_setup(&state, id, &settings, fresh.as_deref().unwrap_or_default()) {
                        last_periods = None;
                        continue;
                    }
                    let saved =
                        AudioSettings { simulate: settings.simulate, ..state.preferences.get().audio };
                    if let Some(fresh) = &fresh {
                        offer_cards_plugged(&state, &app, &settings, &saved, fresh, &now);
                    }
                    if take_the_card_let_go(&state, id, &saved, &settings) {
                        last_periods = None;
                        continue;
                    }
                    if saved == settings {
                        devices = None;
                    } else if move_to_saved(&state, id, &saved, &settings, &mut devices, &mut looks_left) {
                        last_periods = None;
                        continue;
                    }
                    if follow_default_output(&state, id, &settings, &device, &mut default_output) {
                        last_periods = None;
                        continue;
                    }
                }
                let stalled = last_periods == Some(periods);
                last_periods = Some(periods);
                // a phone's system stops calling an application in the background: its audio
                // starts again when it comes back, unless a deck plays meanwhile
                let paused = stalled
                    && !failed
                    && state.hidden.load(std::sync::atomic::Ordering::Relaxed)
                    && !state.is_playing();
                if (failed || stalled) && !paused && restarts.allow(Instant::now()) {
                    warn!("audio {}, restarting it", if failed { "engine failed" } else { "stalled" });
                    if let Err(e) = start_audio_instead_of(&state, id, &settings) {
                        error!("audio could not restart: {e}");
                    }
                    last_periods = None;
                }
            }
        })
        .expect("cannot start the audio watchdog");
}

/// `MainActivity.shown`: Prisme came into sight or went out of it. Android may stop calling the
/// audio of an application out of sight: the watchdog waits for it then, unless a deck plays.
/// Told by the activity, which Android calls on leaving the screen, unlike the page it freezes.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_com_shawiizz_prisme_MainActivity_shown(
    _env: jni::JNIEnv,
    _activity: jni::objects::JObject,
    shown: jni::sys::jboolean,
) {
    if let Some(app) = crate::android_jni::app() {
        app.state::<AppState>()
            .hidden
            .store(shown == jni::sys::JNI_FALSE, std::sync::atomic::Ordering::Relaxed);
    }
}

/// The card chosen, that another application held as the audio started, taken as soon as it
/// lets go of it (tried without stopping the audio meanwhile). True once the audio of session
/// `id` moved to it.
fn take_the_card_let_go(state: &AppState, id: u64, saved: &AudioSettings, current: &AudioSettings) -> bool {
    let held = lock(&state.busy_output).is_some() && saved.output.is_some();
    if !held || saved.same_devices(current) || !output_opens(&stream_settings(saved)) {
        return false;
    }
    info!("the sound card held by another application is free, moving to it");
    match start_audio_instead_of(state, id, saved) {
        Ok(_) => {
            *lock(&state.busy_output) = None;
            state.moved(crate::state::Section::Audio);
        }
        Err(e) => warn!("the sound card let go does not open yet: {e}"),
    }
    true
}

/// While the audio runs on other devices than the saved ones, looks for these whenever
/// the system's devices change (loading the drivers to look is slow, and they must not be
/// loaded over and over), a few times as an interface takes a moment to come up. True
/// once the audio of session `id` has moved, or other audio took its place.
fn move_to_saved(
    state: &AppState,
    id: u64,
    saved: &AudioSettings,
    current: &AudioSettings,
    devices: &mut Option<Vec<Present>>,
    looks_left: &mut u32,
) -> bool {
    let now = system_devices();
    if devices.as_ref() != Some(&now) {
        *devices = Some(now);
        *looks_left = LOOKS_AFTER_A_CHANGE;
    }
    if *looks_left == 0 {
        return false;
    }
    *looks_left -= 1;
    if !devices_available(saved) {
        if *looks_left == 0 {
            info!("the saved audio devices are not among those plugged in");
        }
        return false;
    }
    *looks_left = 0;
    info!("saved audio devices found, moving to them");
    match start_audio_instead_of(state, id, saved) {
        Ok(_) => crate::commands::audio::remember_setup(state, saved),
        Err(e) => {
            warn!("saved audio devices unusable ({e}), back to the previous ones");
            if let Err(e) = start_audio_unless_running(state, current) {
                error!("audio could not restart: {e}");
            }
        }
    }
    true
}

/// Audio on the system's default output (no device chosen) moves when the default changes from
/// `last` to another device than `playing`: a headset connected takes the sound, as in every
/// other program. True once the audio of session `id` moved, or other audio took its place.
fn follow_default_output(
    state: &AppState,
    id: u64,
    settings: &AudioSettings,
    playing: &DeviceRef,
    last: &mut Option<DeviceRef>,
) -> bool {
    if settings.output.is_some() || settings.backend != Backend::default() {
        return false;
    }
    let now = default_output();
    if now == *last {
        return false;
    }
    *last = now.clone();
    match now {
        Some(default) if default.id != playing.id => {
            info!("the system plays on {} now, the audio follows", default.name);
            if let Err(e) = start_audio_instead_of(state, id, settings) {
                error!("audio could not follow the default output: {e}");
            }
            true
        }
        _ => false,
    }
}

/// The cards of the system's devices `now` that were not among those `before`, but the one of
/// the device `playing`.
fn cards_plugged(before: &[Present], now: &[Present], playing: &DeviceRef) -> Vec<Card> {
    let playing_card = now.iter().find(|p| p.device.id == playing.id).map(|p| &p.card.id);
    let mut fresh: Vec<Card> = Vec::new();
    for card in now.iter().map(|p| &p.card) {
        let new = !before.iter().any(|p| p.card.id == card.id) && Some(&card.id) != playing_card;
        if new && !fresh.contains(card) {
            fresh.push(card.clone());
        }
    }
    fresh
}

/// A card plugged in (of those `fresh`) that the DJ set up before: the audio moves to its
/// setup, saved from then on, unless a deck plays (the card is offered then). True once the
/// audio of session `id` moved, or other audio took its place.
fn put_back_setup(state: &AppState, id: u64, settings: &AudioSettings, fresh: &[Card]) -> bool {
    let kept = |card: &Card| state.preferences.read(|p| p.setup_of(&card.name).cloned());
    let Some((card, setup)) = fresh.iter().find_map(|card| Some((card, kept(card)?))) else {
        return false;
    };
    let setup = AudioSettings { simulate: settings.simulate, ..setup };
    if setup == *settings || state.is_playing() {
        return false;
    }
    info!("{} plugged in, the audio set up on it put back", card.name);
    state.update_preferences(|p| p.audio = AudioSettings { simulate: p.audio.simulate, ..setup.clone() });
    match start_audio_instead_of(state, id, &setup) {
        Ok(_) => state.moved(crate::state::Section::Audio),
        Err(e) => {
            warn!("the audio set up on {} does not start yet ({e}): looked for as the saved one", card.name);
            if let Err(e) = start_audio_unless_running(state, settings) {
                error!("audio could not restart: {e}");
            }
        }
    }
    true
}

/// Offers the DJ a sound card plugged in since the last look (of those `fresh`, the system's
/// devices being `now`), unless the audio plays on the system's default output (which a card
/// plugged in may take) and the card was never set up, the saved devices are back (the audio
/// moves to them), or the DJ chose not to use it. Using it puts back its setup, else plays on it
/// and listens to it for the turntables if they are listened to.
fn offer_cards_plugged(
    state: &AppState,
    app: &AppHandle,
    settings: &AudioSettings,
    saved: &AudioSettings,
    fresh: &[Card],
    now: &[Present],
) {
    if !saved.same_devices(settings) && devices_available(saved) {
        return;
    }
    let declined = state.preferences.read(|p| p.declined_sound_cards.clone());
    let Some(card) = fresh.iter().find(|card| !declined.contains(&card.id)).cloned() else { return };
    let kept = state.preferences.read(|p| p.setup_of(&card.name).cloned());
    // on the system's default output, a card is offered while a controller with no mixer of
    // its own is plugged in (its own, most likely), or once set up; any other may become the
    // default, which the audio follows
    let controller = state.all_in_one();
    if settings.output.is_none() && controller.is_none() && kept.is_none() {
        return;
    }
    let side = |kind: DeviceKind| {
        now.iter()
            .find(|p| p.card.id == card.id && p.kind == kind)
            .map(|p| DeviceChoice { id: p.device.id.clone(), name: p.device.name.clone() })
    };
    let input = side(DeviceKind::Input).filter(|_| settings.input.is_some());
    let settings = match kept {
        Some(kept) => AudioSettings { simulate: settings.simulate, ..kept },
        None => AudioSettings {
            backend: Backend::SYSTEM,
            output: side(DeviceKind::Output).or_else(|| settings.output.clone()),
            input: input.or_else(|| settings.input.clone()),
            buffer_frames: None,
            ..settings.clone()
        },
    };
    let offer = CardOffer { controller, card: card.id, name: card.name, settings };
    info!("sound card {} plugged in, offered", offer.name);
    let _ = app.emit(CARD_PLUGGED_EVENT, offer);
}

/// The name of the card `device` is a side of ("PIONEER DDJ-SB2"), else its own.
pub fn card_of(device: &DeviceRef) -> String {
    let present = system_devices().into_iter().find(|p| p.device.id == device.id);
    present.map_or_else(|| device.name.clone(), |p| p.card.name)
}

/// With no audio at all (no device when Prisme started, or a restart that failed), starts it
/// on the saved devices, else the default ones, whenever the system's devices change.
fn start_when_devices_change(state: &AppState, devices: &mut Option<Vec<Present>>) {
    let now = system_devices();
    if devices.as_ref() == Some(&now) {
        return;
    }
    *devices = Some(now);
    let saved = state.preferences.get().audio;
    let defaults = AudioSettings { simulate: saved.simulate, ..Default::default() };
    let started =
        start_audio_unless_running(state, &saved).or_else(|_| start_audio_unless_running(state, &defaults));
    if let Ok(Some(_)) = started {
        info!("audio started on the devices there are");
    }
}

/// The DJ let Prisme listen to the inputs: the saved audio, which was refused them, starts
/// unless it runs.
fn take_the_inputs(state: &AppState) {
    match restart_saved_audio(state) {
        Ok(false) => {}
        Ok(true) => {
            info!("the inputs allowed, the saved audio starts");
        }
        Err(e) => warn!("the inputs allowed, but the saved audio could not start: {e}"),
    }
}

/// Tries `settings` again until their device is back, unless other settings start the audio
/// meanwhile (the user picked other devices): at once when the DJ answers for a USB card, which
/// Android asks for again once plugged in again.
fn recover(state: &AppState, settings: &AudioSettings) {
    let mut waits = std::iter::repeat_n(QUICK_RETRY, QUICK_RETRIES).chain(std::iter::repeat(RETRY));
    // each reason told once: the device may stay away for hours
    let mut told = String::new();
    loop {
        let answers = usb_asks::answers();
        match start_audio_unless_running(state, settings) {
            Ok(Some(_)) => {
                info!("audio device back");
                return;
            }
            // other settings run it: the user picked other devices
            Ok(None) => return,
            Err(e) => {
                let reason = e.to_string();
                if reason != told {
                    info!("audio unavailable, tried again until it is back: {reason}");
                    told = reason;
                }
            }
        }
        usb_asks::wait_for_answer(answers, waits.next().unwrap_or(RETRY));
    }
}

/// Recent restarts, to stop restarting a failure that keeps coming back.
#[derive(Default)]
struct Restarts(VecDeque<Instant>);

impl Restarts {
    fn allow(&mut self, now: Instant) -> bool {
        while self.0.front().is_some_and(|&t| now.duration_since(t) > RESTART_WINDOW) {
            self.0.pop_front();
        }
        let allowed = self.0.len() < MAX_RESTARTS;
        if allowed {
            self.0.push_back(now);
        }
        allowed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restarts_are_limited_within_the_window() {
        let mut restarts = Restarts::default();
        let start = Instant::now();
        assert!((0..MAX_RESTARTS).all(|i| restarts.allow(start + Duration::from_secs(i as u64))));
        assert!(!restarts.allow(start + Duration::from_secs(30)));
        assert!(restarts.allow(start + RESTART_WINDOW + Duration::from_secs(1)));
    }
}

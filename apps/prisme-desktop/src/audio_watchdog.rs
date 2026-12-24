//! Keeps the audio going, with the decks where they were: restarts it when its device
//! comes back after a loss, when the engine failed, or when the driver stopped calling it,
//! moves it to the saved devices once they appear (the audio started on the default ones
//! because the interface was off) and to a device made for DJs plugged in while nothing plays or
//! that Windows moved the sound to, follows Windows' default output when it plays on it, starts
//! it when devices appear if there was none, and on the saved devices once the DJ lets Prisme
//! listen to their inputs or open their USB card.

use crate::audio_host::{devices_available, main_stream};
use crate::commands::audio::{
    apply_rig, restart_planned_audio, start_audio_instead_of, start_audio_unless_running,
};
use crate::dto::AudioSettings;
use crate::input_access;
use crate::rig::audio::settings_of;
use crate::rig::discovery::Plugged;
use crate::state::{lock, AppState};
use prisme_audio_io::{
    default_output, output_opens, plain_device_name, system_devices, usb_asks, DeviceRef, Present,
};
use std::collections::VecDeque;
use std::sync::atomic::Ordering;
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
/// The page is told the name of the device the sound moved to by itself.
pub const SOUND_MOVED_EVENT: &str = "sound-moved";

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
            let mut plugs = Plugs::default();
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
                        s.plan.clone(),
                    )
                });
                let Some((id, lost, failed, periods, settings, device, plan)) = session else {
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
                    recover(&app, &state, &settings, &mut plugs);
                    last_periods = None;
                    continue;
                }
                let look = answered || plugs.moving() || last_look.elapsed() >= RETRY;
                if look {
                    last_look = Instant::now();
                    if take_what_is_plugged(&app, &state, &mut plugs) {
                        last_periods = None;
                        continue;
                    }
                }
                // a controller comes in several times, and Windows may play on it meanwhile
                if look && !plugs.moving() {
                    let plan = state.rig_plan();
                    state.follow_headphones(&plan);
                    let saved = settings_of(&plan);
                    if take_the_card_let_go(&state, id, &saved, &settings) {
                        last_periods = None;
                        continue;
                    }
                    if saved == settings {
                        devices = None;
                    } else if saved.same_on(&settings, prisme_audio_io::default_output().as_ref()) {
                        // the computer's own card, whether the system plays on it by default or not
                        if let Some(session) = lock(&state.session).as_mut().filter(|s| s.id == id) {
                            session.settings = saved;
                        }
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
                let paused =
                    stalled && !failed && state.hidden.load(Ordering::Relaxed) && !state.is_playing();
                let ailing = (failed || stalled) && !paused;
                if ailing && restarts.allow(Instant::now()) {
                    warn!("audio {}, restarting it", if failed { "engine failed" } else { "stalled" });
                    // a maker's driver that stalls again and again is left for the system's
                    let left = stalled && restarts.again() && state.leave_the_makers_drivers(&plan);
                    let wanted = if left { state.rig_settings() } else { settings };
                    if let Err(e) = start_audio_instead_of(&state, id, &wanted) {
                        error!("audio could not restart: {e}");
                    }
                    last_periods = None;
                } else {
                    tell_stalled(&state, id, ailing && stalled);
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
        app.state::<AppState>().hidden.store(shown == jni::sys::JNI_FALSE, Ordering::Relaxed);
    }
}

/// The card chosen, that another application held as the audio started, taken as soon as it
/// lets go of it (tried without stopping the audio meanwhile). True once the audio of session
/// `id` moved to it.
fn take_the_card_let_go(state: &AppState, id: u64, saved: &AudioSettings, current: &AudioSettings) -> bool {
    let held = lock(&state.busy_output).is_some() && saved.main_output().is_some_and(|o| o.device.is_some());
    if !held || saved.same_devices(current) || !output_opens(&main_stream(saved)) {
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
        Ok(_) => {}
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
    if !settings.plays_on_the_default() {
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

/// The name of the card `device` is a side of ("PIONEER DDJ-SB2"), else its own.
pub fn card_of(device: &DeviceRef) -> String {
    let present = system_devices().into_iter().find(|p| p.device.id == device.id);
    plain_device_name(&present.map_or_else(|| device.name.clone(), |p| p.card.name))
}

/// With no audio at all (no device when Prisme started, or a restart that failed), starts it
/// on the saved devices, else the default ones, whenever the system's devices change.
fn start_when_devices_change(state: &AppState, devices: &mut Option<Vec<Present>>) {
    let now = system_devices();
    if devices.as_ref() == Some(&now) {
        return;
    }
    *devices = Some(now);
    state.rig_forget_devices();
    state.rig_autowire();
    let saved = state.rig_settings();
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
    match restart_planned_audio(state) {
        Ok(false) => {}
        Ok(true) => {
            info!("the inputs allowed, the saved audio starts");
        }
        Err(e) => warn!("the inputs allowed, but the saved audio could not start: {e}"),
    }
}

/// The devices plugged in, from one look to the next. A device comes in several times, the card of
/// a controller before its MIDI: a change is told once nothing moves any more.
#[derive(Default)]
struct Plugs {
    seen: Option<(Vec<Present>, Vec<Plugged>)>,
    told: Option<(Vec<Present>, Vec<Plugged>)>,
}

impl Plugs {
    /// Something came or went at the last look.
    fn moving(&self) -> bool {
        self.seen != self.told
    }

    /// Looks at what is plugged in `now`: once it has changed and is still so, whether anything
    /// came. The first look tells nothing.
    fn look(&mut self, now: (Vec<Present>, Vec<Plugged>)) -> Option<bool> {
        let still = self.seen.as_ref() == Some(&now);
        self.seen = Some(now);
        if self.told.is_none() {
            self.told.clone_from(&self.seen);
        }
        let ((cards, controllers), (old_cards, old_controllers)) = (self.seen.as_ref()?, self.told.as_ref()?);
        if !still || !self.moving() {
            return None;
        }
        let arrived = cards.iter().any(|c| !old_cards.contains(c))
            || controllers.iter().any(|c| !old_controllers.contains(c));
        self.told.clone_from(&self.seen);
        Some(arrived)
    }
}

/// Looks at the devices plugged in: the rig follows, and the audio if its cables changed. Whether
/// they did.
fn take_what_is_plugged(app: &AppHandle, state: &AppState, plugs: &mut Plugs) -> bool {
    let controllers = lock(&state.rig_controllers).clone();
    let Some(arrived) = plugs.look((system_devices(), controllers)) else { return false };
    let change = state.rig_devices_changed(arrived);
    if !change.wired {
        return false;
    }
    if let Err(e) = apply_rig(state) {
        warn!("the audio could not follow the devices plugged in: {e}");
    }
    if let Some(device) = change.moved_to {
        info!("the sound goes to {device}, just plugged in");
        let _ = app.emit(SOUND_MOVED_EVENT, device);
    }
    true
}

/// Starts the audio again after a device was lost: on the devices the rig has now if the audience
/// hears one of them (an interface that only feeds the decks, unplugged, does not stop the music),
/// else on `settings` until their device is back, unless other settings start the audio meanwhile
/// (the user picked other devices): at once when the DJ answers for a USB card, which Android
/// asks for again once plugged in again.
fn recover(app: &AppHandle, state: &AppState, settings: &AudioSettings, plugs: &mut Plugs) {
    let mut waits = std::iter::repeat_n(QUICK_RETRY, QUICK_RETRIES).chain(std::iter::repeat(RETRY));
    // each reason told once: the device may stay away for hours
    let mut told = String::new();
    loop {
        let answers = usb_asks::answers();
        take_what_is_plugged(app, state, plugs);
        let plan = state.rig_plan();
        let wanted = if plan.missing.is_none() { settings_of(&plan) } else { settings.clone() };
        match start_audio_unless_running(state, &wanted) {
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

/// Whether the driver of the audio of session `id` no longer calls it, restarted in vain.
fn tell_stalled(state: &AppState, id: u64, stalled: bool) {
    if let Some(session) = lock(&state.session).as_ref().filter(|s| s.id == id) {
        session.stats.stalled.store(stalled, Ordering::Relaxed);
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

    /// The last one came after another.
    fn again(&self) -> bool {
        self.0.len() > 1
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use prisme_audio_io::{Card, CardKind, DeviceKind};

    #[test]
    fn what_is_plugged_in_is_told_once_it_no_longer_moves() {
        let card = |id: &str| Present {
            device: DeviceRef { id: id.into(), name: id.into() },
            kind: DeviceKind::Output,
            card: Card { id: id.into(), name: id.into(), kind: CardKind::Plugged },
        };
        let model = crate::controller_profiles::of("DDJ-FLX4").expect("a DDJ-FLX4");
        let controller = || Plugged::of(&model, Some("DDJ-FLX4"), true);
        let mut plugs = Plugs::default();
        let alone = || (vec![card("speakers")], Vec::new());
        assert_eq!(plugs.look(alone()), None, "as it was at the start");
        assert_eq!(plugs.look(alone()), None);
        assert!(!plugs.moving());
        // the controller's card comes first, its MIDI after
        assert_eq!(plugs.look((vec![card("speakers"), card("FLX4")], Vec::new())), None);
        assert!(plugs.moving());
        let both = || (vec![card("speakers"), card("FLX4")], vec![controller()]);
        assert_eq!(plugs.look(both()), None);
        assert_eq!(plugs.look(both()), Some(true));
        assert_eq!(plugs.look(both()), None, "told once");
        assert_eq!(plugs.look(alone()), None);
        assert_eq!(plugs.look(alone()), Some(false), "gone");
    }

    #[test]
    fn restarts_are_limited_within_the_window() {
        let mut restarts = Restarts::default();
        let start = Instant::now();
        assert!((0..MAX_RESTARTS).all(|i| restarts.allow(start + Duration::from_secs(i as u64))));
        assert!(!restarts.allow(start + Duration::from_secs(30)));
        assert!(restarts.allow(start + RESTART_WINDOW + Duration::from_secs(1)));
    }
}

//! The connections: the devices there are, the rig the DJ keeps of them, and the schematic the
//! page draws. Nothing is cabled by itself but a controller, once, the first time it is there.

pub mod audio;
pub mod discovery;
pub mod matching;
pub mod view;

use crate::dto::SchematicDto;
use crate::state::{lock, AppState, Section};
use discovery::Plugged;
use prisme_audio_io::{system_devices, Present};
use prisme_rig::{Device, Rig};
use std::time::{Duration, Instant};

/// What is plugged in is looked at again after this: the system takes a while to tell it, and one
/// change of the rig asks it several times.
const LOOKED_FOR: Duration = Duration::from_millis(500);

/// The devices listed, what they were listed on, and when that was last looked at.
#[derive(Default)]
pub struct Listed {
    seen: Option<(Vec<Present>, Vec<Plugged>, Rig)>,
    looked: Option<Instant>,
    devices: Vec<Device>,
    /// The devices are those of a test, whatever is plugged into the computer.
    #[cfg(test)]
    stand_in: bool,
}

#[cfg(test)]
impl Listed {
    pub fn stand_in(&mut self, devices: Vec<Device>) {
        self.devices = devices;
        self.stand_in = true;
    }
}

impl AppState {
    pub fn rig(&self) -> Rig {
        self.preferences.read(|p| p.wiring.clone())
    }

    /// The devices plugged in now, listed again if one came or went, or the DJ chose another
    /// driver of one.
    pub fn rig_devices(&self) -> Vec<Device> {
        #[cfg(test)]
        if lock(&self.rig_listed).stand_in {
            return lock(&self.rig_listed).devices.clone();
        }
        let controllers = lock(&self.rig_controllers).clone();
        let rig = self.rig();
        let mut listed = lock(&self.rig_listed);
        let looked = listed.looked.is_some_and(|at| at.elapsed() < LOOKED_FOR);
        let now = match &listed.seen {
            Some((present, ..)) if looked => present.clone(),
            _ => {
                listed.looked = Some(Instant::now());
                system_devices()
            }
        };
        let seen = listed.seen.as_ref();
        let same_plugged =
            seen.is_some_and(|(present, plugged, _)| *present == now && *plugged == controllers);
        if !same_plugged {
            discovery::forget_listed();
        }
        if !same_plugged || seen.is_some_and(|(.., kept)| kept.setups != rig.setups) {
            listed.devices = discovery::discover(&controllers, &rig);
            listed.seen = Some((now, controllers, rig));
        }
        listed.devices.clone()
    }

    /// The devices as they were last listed: what came or went since is looked for every other second
    /// (see `audio_watchdog`).
    pub fn rig_devices_known(&self) -> Vec<Device> {
        let known = |listed: &Listed| listed.seen.is_some().then(|| listed.devices.clone());
        let devices = known(&lock(&self.rig_listed));
        devices.unwrap_or_else(|| self.rig_devices())
    }

    /// Lists the devices again at the next look.
    pub fn rig_forget_devices(&self) {
        lock(&self.rig_listed).seen = None;
    }

    /// Changes the rig: kept, and told to the page.
    pub fn edit_rig<R>(&self, edit: impl FnOnce(&mut Rig) -> R) -> R {
        let devices = self.rig_devices();
        let mut result = None;
        self.update_preferences(|p| {
            p.wiring.observe(&devices);
            result = Some(edit(&mut p.wiring));
        });
        self.moved(Section::Rig);
        result.expect("the rig was edited")
    }

    /// Looks at the devices again once some came or went.
    pub fn rig_devices_changed(&self) {
        *lock(&self.refused) = None;
        self.rig_forget_devices();
        let devices = self.rig_devices();
        self.update_preferences(|p| p.wiring.observe(&devices));
        self.moved(Section::Rig);
    }

    /// Gives the controllers met for the first time their usual cables, to be told to the DJ:
    /// whether any was given some.
    pub fn cable_those_met(&self) -> bool {
        let (devices, decks) = (self.rig_devices(), self.decks_in_use());
        if !self.rig().meets(&devices) {
            return false;
        }
        let cabled = self.edit_rig(|rig| rig.cable_those_met(&devices, decks));
        let some = !cabled.is_empty();
        lock(&self.cabled).extend(cabled);
        some
    }

    /// The schematic of the connections.
    pub fn schematic(&self) -> SchematicDto {
        view::schematic(&self.rig(), &self.rig_devices(), &self.rig_plan())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use prisme_rig::testing::{card, controller};
    use prisme_rig::{DeviceKey, Sink, Source, Span};
    use prisme_session::JsonFile;

    fn rigged(devices: Vec<Device>, to: &str) -> AppState {
        let state = AppState::new(JsonFile::in_memory(Default::default()));
        lock(&state.rig_listed).stand_in(devices);
        let output = Sink::Output { device: DeviceKey::new(to), span: Span::pair(0) };
        state.edit_rig(|rig| rig.connect(Source::Master, output, 2)).unwrap();
        state
    }

    #[test]
    fn a_controller_is_cabled_as_it_is_met_and_told_once() {
        let state = AppState::new(JsonFile::in_memory(Default::default()));
        lock(&state.rig_listed).stand_in(vec![card("umc", 4, 4), controller("flx4", 4)]);
        let before = state.revision();
        assert!(state.cable_those_met());
        assert_eq!(state.rig().cables.len(), 5);
        assert!(state.moved_since(before).contains(&Section::Rig), "the page shows them");
        assert_eq!(lock(&state.cabled).len(), 1);
        let after = state.revision();
        state.edit_rig(|rig| rig.cables.clear());
        assert!(!state.cable_those_met(), "cut by the DJ, nothing comes back");
        assert!(state.moved_since(after).contains(&Section::Rig));
        let looked = state.revision();
        assert!(!state.cable_those_met());
        assert_eq!(state.moved_since(looked), [], "nothing is written for a look");
    }

    #[test]
    fn the_cables_are_the_same_once_a_device_is_back() {
        let state = rigged(vec![card("umc", 4, 4)], "umc");
        let before = state.rig_plan();
        lock(&state.rig_listed).stand_in(vec![card("speakers", 2, 0)]);
        state.rig_devices_changed();
        let away = state.rig_plan();
        assert!(away.outputs.is_empty() && away.missing.as_deref() == Some("umc"), "it plays nowhere else");
        lock(&state.rig_listed).stand_in(vec![card("speakers", 2, 0), card("umc", 4, 4)]);
        state.rig_devices_changed();
        assert_eq!(state.rig_plan(), before);
    }
}

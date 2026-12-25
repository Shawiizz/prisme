//! The connections: the devices there are, the rig the DJ keeps of them, and the schematic the
//! page draws. Nothing is cabled by itself.

pub mod audio;
pub mod discovery;
pub mod matching;
pub mod view;

use crate::dto::SchematicDto;
use crate::state::{lock, AppState, Section};
use discovery::Plugged;
use prisme_audio_io::{system_devices, Present};
use prisme_rig::{Device, Rig};

/// The devices listed, and what they were listed on.
#[derive(Default)]
pub struct Listed {
    seen: Option<(Vec<Present>, Vec<Plugged>, Rig)>,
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
        self.preferences.read(|p| p.rig.clone())
    }

    /// The devices plugged in now, listed again if one came or went, or the DJ chose another
    /// driver of one.
    pub fn rig_devices(&self) -> Vec<Device> {
        #[cfg(test)]
        if lock(&self.rig_listed).stand_in {
            return lock(&self.rig_listed).devices.clone();
        }
        let now = system_devices();
        let controllers = lock(&self.rig_controllers).clone();
        let rig = self.rig();
        let mut listed = lock(&self.rig_listed);
        let current = listed.seen.as_ref().is_some_and(|(present, plugged, kept)| {
            *present == now && *plugged == controllers && kept.setups == rig.setups
        });
        if !current {
            discovery::forget_listed();
            listed.devices = discovery::discover(&controllers, &rig);
            listed.seen = Some((now, controllers, rig));
        }
        listed.devices.clone()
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
            p.rig.observe(&devices);
            result = Some(edit(&mut p.rig));
        });
        self.moved(Section::Rig);
        result.expect("the rig was edited")
    }

    /// Looks at the devices again once some came or went.
    pub fn rig_devices_changed(&self) {
        *lock(&self.refused) = None;
        self.rig_forget_devices();
        let devices = self.rig_devices();
        self.update_preferences(|p| p.rig.observe(&devices));
        self.moved(Section::Rig);
    }

    /// The schematic of the connections.
    pub fn schematic(&self) -> SchematicDto {
        view::schematic(&self.rig(), &self.rig_devices(), &self.rig_plan())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use prisme_rig::testing::card;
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

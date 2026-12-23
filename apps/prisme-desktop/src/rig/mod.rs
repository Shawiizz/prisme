//! The connections: the devices there are, the rig the DJ keeps of them, and the schematic the
//! page draws.

pub mod audio;
pub mod discovery;
mod matching;
pub mod view;

use crate::dto::SchematicDto;
use crate::state::{lock, AppState, Section};
use discovery::Plugged;
use prisme_audio_io::{system_devices, Present};
use prisme_rig::{Context, Device, Rig};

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

/// What devices that came or went did to the rig.
pub struct DevicesChanged {
    /// Its cables changed.
    pub wired: bool,
    /// The name of the device the sound went to.
    pub moved_to: Option<String>,
}

impl AppState {
    /// What the wiring depends on besides the devices.
    pub fn rig_context(&self) -> Context {
        Context { decks: self.preferences.read(|p| p.dj.decks()), mobile: cfg!(mobile) }
    }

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

    /// Changes the rig on the devices plugged in: kept, and told to the page.
    pub fn edit_rig<R>(&self, edit: impl FnOnce(&mut Rig, &[Device], Context) -> R) -> R {
        let devices = self.rig_devices();
        let ctx = self.rig_context();
        let mut result = None;
        self.update_preferences(|p| result = Some(edit(&mut p.rig, &devices, ctx)));
        self.moved(Section::Rig);
        result.expect("the rig was edited")
    }

    /// Lays the cables the rig lacks on the devices plugged in.
    pub fn rig_autowire(&self) -> bool {
        let devices = self.rig_devices();
        let ctx = self.rig_context();
        let mut rig = self.rig();
        if !rig.autowire(&devices, ctx) {
            return false;
        }
        self.update_preferences(|p| p.rig = rig);
        self.moved(Section::Rig);
        true
    }

    /// The name of the device whose inputs go to the decks when they are asked for.
    pub fn rig_input_device(&self) -> Option<String> {
        self.rig().input_device(&self.rig_devices()).map(|d| d.name.clone())
    }

    /// Looks at the devices again once some came or went, `arrived` if any came: while nothing
    /// plays, the sound goes to one made for DJs just plugged in unless the DJ chose where it goes.
    pub fn rig_devices_changed(&self, arrived: bool) -> DevicesChanged {
        *lock(&self.unopened) = None;
        self.rig_forget_devices();
        let devices = self.rig_devices();
        let ctx = self.rig_context();
        let before = self.rig();
        let mut rig = before.clone();
        if arrived && !self.is_playing() {
            rig.autowire(&devices, ctx);
        } else {
            rig.observe(&devices);
        }
        let moved_to = rig.home().filter(|home| before.home() != Some(*home));
        let moved_to = moved_to.and_then(|home| devices.iter().find(|d| d.key == *home));
        let change =
            DevicesChanged { wired: rig.cables != before.cables, moved_to: moved_to.map(|d| d.name.clone()) };
        self.update_preferences(|p| p.rig = rig);
        self.moved(Section::Rig);
        change
    }

    /// The schematic of the connections.
    pub fn schematic(&self) -> SchematicDto {
        view::schematic(&self.rig(), &self.rig_devices(), &self.rig_plan(), self.rig_context())
    }
}

//! The connections: the devices there are, the rig the DJ keeps of them, and the schematic the
//! page draws.

pub mod audio;
pub mod discovery;
mod matching;
pub mod view;

use crate::dto::SchematicDto;
use crate::state::{lock, AppState, Refused, Section};
use discovery::Plugged;
use prisme_audio_io::{system_devices, Backend, Present};
use prisme_rig::{Context, Device, Endpoint, Plan, Rig};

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

    /// The devices plugged in now, each with the driver to reach it by first: its maker's, unless
    /// it did not open.
    pub fn rig_devices(&self) -> Vec<Device> {
        let mut devices = self.listed_devices();
        let refused = lock(&self.refused);
        devices.iter_mut().filter(|d| refused.drivers.contains(&d.key)).for_each(Device::prefer_the_systems);
        devices
    }

    /// Has the cards that `plan` reaches by their maker's driver of its own choice reached by the
    /// system's from now on. Whether there were any.
    pub fn leave_the_makers_drivers(&self, plan: &Plan) -> bool {
        let rig = self.rig();
        let chosen_by_prisme =
            |e: &&Endpoint| e.driver.backend != Backend::SYSTEM && rig.setup_of(&e.device).driver.is_none();
        let mut refused = lock(&self.refused);
        let before = refused.drivers.len();
        let endpoints = plan.outputs.iter().chain(&plan.inputs);
        refused.drivers.extend(endpoints.filter(chosen_by_prisme).map(|e| e.device.clone()));
        refused.drivers.len() > before
    }

    /// The devices plugged in now, listed again if one came or went, or the DJ chose another
    /// driver of one.
    fn listed_devices(&self) -> Vec<Device> {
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
        self.rig().input_device(&self.rig_devices()).map(|d| d.title().to_owned())
    }

    /// Looks at the devices again once some came or went, `arrived` if any came: the sound goes to
    /// one made for DJs just plugged in unless the DJ chose where it goes, while nothing plays or
    /// once the system took it there already.
    pub fn rig_devices_changed(&self, arrived: bool) -> DevicesChanged {
        *lock(&self.refused) = Refused::default();
        self.rig_forget_devices();
        let devices = self.rig_devices();
        let ctx = self.rig_context();
        let before = self.rig();
        let mut rig = before.clone();
        if arrived && (!self.is_playing() || taken_away(&rig, &devices)) {
            rig.autowire(&devices, ctx);
        } else {
            rig.observe(&devices);
        }
        let moved_to = rig.home().filter(|home| before.home() != Some(*home));
        let moved_to = moved_to.and_then(|home| devices.iter().find(|d| d.key == *home));
        let change = DevicesChanged {
            wired: rig.cables != before.cables,
            moved_to: moved_to.map(|d| d.title().into()),
        };
        self.update_preferences(|p| p.rig = rig);
        self.moved(Section::Rig);
        change
    }

    /// The schematic of the connections.
    pub fn schematic(&self) -> SchematicDto {
        view::schematic(&self.rig(), &self.rig_devices(), &self.rig_plan(), self.rig_context())
    }
}

/// Whether the system took the sound of `rig` away from the computer's own card: it plays by
/// default on one for DJs.
fn taken_away(rig: &Rig, devices: &[Device]) -> bool {
    let home = rig.home().and_then(|home| devices.iter().find(|d| d.key == *home));
    home.is_some_and(|d| d.computer && d.driver(None).is_some_and(|driver| driver.output.is_some()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::bench::Bench;
    use prisme_rig::{DeviceKey, Driver, Handle};
    use prisme_session::JsonFile;

    #[test]
    fn a_controller_plugged_in_takes_the_sound_of_a_deck_playing_only_if_the_system_goes_there() {
        let device = |key: &str, output: Option<&str>, outputs| Device {
            key: DeviceKey::new(key),
            name: key.into(),
            drivers: vec![Driver {
                backend: Backend::SYSTEM,
                output: output.map(|id| Handle { id: id.into(), name: id.into() }),
                input: None,
                outputs,
                inputs: 0,
                sample_rate: 48_000,
                buffer_range: None,
            }],
            controller: None,
            computer: key == "computer",
            built_in: key == "computer",
        };
        let flx4 = || Device {
            controller: crate::controller_profiles::of("DDJ-FLX4")
                .map(|model| Plugged::of(&model, Some("DDJ-FLX4"), true).controller),
            ..device("ddj-flx4", Some("line"), 4)
        };
        let bench = Bench::new();
        let state = &bench.state;
        let plug = |devices| lock(&state.rig_listed).stand_in(devices);
        plug(vec![device("computer", None, 2)]);
        state.rig_autowire();
        bench.load(0, 60.0, None);
        bench.press("deck1.play", 1.0).unwrap();
        bench.run(0.1);
        plug(vec![device("computer", None, 2), flx4()]);
        assert_eq!(state.rig_devices_changed(true).moved_to, None, "the computer still plays");
        plug(vec![device("computer", Some("speakers"), 2), flx4()]);
        let change = state.rig_devices_changed(true);
        assert!(change.wired);
        assert_eq!(change.moved_to.as_deref(), Some("Pioneer DDJ-FLX4"));
    }

    #[test]
    fn a_card_whose_makers_driver_does_not_open_is_reached_by_the_systems_until_devices_change() {
        let by = |backend| {
            let side = |id: &str| Some(Handle { id: id.into(), name: id.into() });
            Driver {
                backend,
                output: side("out"),
                input: side("in"),
                outputs: 4,
                inputs: 4,
                sample_rate: 48_000,
                buffer_range: None,
            }
        };
        let card = Device {
            key: DeviceKey::new("umc404hd"),
            name: "UMC404HD".into(),
            drivers: vec![by(Backend::Asio), by(Backend::SYSTEM)],
            controller: None,
            computer: false,
            built_in: false,
        };
        let state = AppState::new(JsonFile::in_memory(Default::default()));
        lock(&state.rig_listed).stand_in(vec![card]);
        state.rig_autowire();
        let driver = |plan: &Plan| plan.outputs[0].driver.backend;
        let plan = state.rig_plan();
        assert_eq!(driver(&plan), Backend::Asio);
        assert!(state.leave_the_makers_drivers(&plan));
        let plan = state.rig_plan();
        assert_eq!(driver(&plan), Backend::SYSTEM);
        assert!(!state.leave_the_makers_drivers(&plan), "none is left to leave");
        state.rig_devices_changed(false);
        assert_eq!(driver(&state.rig_plan()), Backend::Asio);
    }
}

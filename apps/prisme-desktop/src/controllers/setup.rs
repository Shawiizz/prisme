//! The controllers in use and what drives what: the profiles, what was learnt over them, the
//! choices of the DJ kept in `controllers.json`; what the interface is shown of them.

use super::{base_port_name, in_order, port_of, ControllerSetup, Controllers, KeyWays, Models, Shown, Use};
use crate::controller_profiles;
use crate::dto::{ControllerDto, ControllersDto, OfferedProfileDto};
use crate::error::{AppError, AppResult};
use crate::rig::discovery::Plugged;
use crate::state::{lock, AppState, Section};
use prisme_control::hid::{self, Field};
use prisme_control::{Control, Encoding, Key, Mapping, Mappings, Model, Profile, Reader, JOG_STEPS_PER_TURN};
use prisme_session::JsonFile;
use std::collections::{BTreeSet, HashMap};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::{AppHandle, Manager};
use tracing::warn;

impl Controllers {
    pub fn new(setup: JsonFile<ControllerSetup>) -> Self {
        let controllers = Self {
            setup,
            plugged: Mutex::new(Vec::new()),
            mappings: Mutex::new(Mappings::default()),
            learning: Mutex::new(None),
            just_learnt: Mutex::new(None),
            reader: Mutex::new(Reader::default()),
            connections: Mutex::new(Vec::new()),
            holdings: Mutex::new(Vec::new()),
            keys: Mutex::new(KeyWays::default()),
            hid_fields: Mutex::new(HashMap::new()),
        };
        controllers.layer();
        controllers
    }

    /// The profiles were read again: what they map, and the lights they give (shown at the
    /// next tick of [`Self::tick`]).
    pub fn profiles_changed(&self) {
        self.layer();
        for connection in lock(&self.connections).iter_mut() {
            connection.set_profile(self.profile(&connection.device));
            connection.jog_steps.set(self.jog_steps_per_turn(&connection.device));
        }
    }

    /// What `device` drives now, as a profile: its model's, the controls the DJ learnt on it
    /// on top, and the actions of its model no control drives any more (taken off, or learnt
    /// on another control).
    pub fn as_profile(&self, device: &str) -> Profile {
        let chosen = self.setup.read(|s| s.profile(device).map(str::to_owned));
        let known = controller_profiles::current().chosen(device, chosen.as_deref()).cloned();
        let name = base_port_name(device);
        let mut profile = known.as_ref().map_or_else(
            || Profile { name: name.clone(), ports: vec![name], ..Profile::default() },
            |k| (*k.profile).clone(),
        );
        (profile.verified, profile.variant) = (false, false);
        let learnt: Vec<Mapping> = self.setup.read(|s| s.learnt().of(device).cloned().collect());
        let layered = lock(&self.mappings);
        let driven: Vec<&Mapping> = layered.of(device).collect();
        let learnt_on = |m: &Mapping| learnt.iter().any(|l| l.control == m.control && l.shift == m.shift);
        for dropped in known.iter().flat_map(|k| k.model.mappings(device)) {
            let target = dropped.target.as_str();
            if !driven.contains(&&dropped) && !learnt_on(&dropped) && !profile.off.iter().any(|t| t == target)
            {
                profile.off.push(target.to_owned());
            }
        }
        for (at, mapping) in learnt.iter().enumerate() {
            let name = format!("{}-{}", mapping.target.as_str().replace('.', "-"), at + 1);
            profile.learnt.insert(name, Key::learnt(&mapping.binding));
        }
        profile
    }

    /// The model of `device`, as its profile names it, else as its port does.
    pub fn model_name(&self, device: &str) -> String {
        self.profile(device).map_or_else(|| base_port_name(device), |p| p.name.clone())
    }

    /// The profile of `device`: the one the DJ chose for it, else its model's.
    pub(super) fn profile(&self, device: &str) -> Option<Arc<Model>> {
        let chosen = self.setup.read(|s| s.profile(device).map(str::to_owned));
        controller_profiles::current().chosen(device, chosen.as_deref()).map(|k| k.model.clone())
    }

    /// Steps in a turn of the jog wheels of `device`.
    pub(super) fn jog_steps_per_turn(&self, device: &str) -> f64 {
        self.profile(device).map_or(JOG_STEPS_PER_TURN, |p| p.jog_steps_per_turn)
    }

    /// Looks a while after Prisme starts, once a day at most, for the controller profiles
    /// published since: those that came drive their controllers at once.
    pub fn keep_profiles_up_to_date(app: AppHandle) {
        const AFTER_START: Duration = Duration::from_secs(20);
        let spawned = std::thread::Builder::new().name("prisme-profiles".into()).spawn(move || {
            std::thread::sleep(AFTER_START);
            if !controller_profiles::update_due() {
                return;
            }
            match tauri::async_runtime::block_on(controller_profiles::update()) {
                Ok(0) => {}
                Ok(_) => {
                    let controllers = app.state::<Controllers>();
                    controllers.profiles_changed();
                    controllers.show(&app.state::<AppState>());
                }
                Err(e) => warn!("controller profiles not looked for: {e}"),
            }
        });
        if let Err(e) = spawned {
            warn!("controller profiles not looked for: {e}");
        }
    }

    pub fn setup(&self) -> ControllerSetup {
        self.setup.get()
    }

    /// Looks for the controllers plugged in now, and shows them.
    pub fn look(&self, state: &AppState) {
        *lock(&self.plugged) = Self::plugged();
        self.show(state);
    }

    /// Shows the interface the controllers, what they drive, the action being learnt: its
    /// section moves if any of it changed.
    pub fn show(&self, state: &AppState) {
        let shown = Shown {
            listed: self.listed(),
            profiles: Models(controller_profiles::current()),
            mappings: lock(&self.mappings).all().to_vec(),
            clock_output: self.setup.read(|s| s.clock_output.clone()),
            learning: lock(&self.learning).as_ref().map(|l| l.target.clone()),
        };
        state.controllers.set(shown);
        self.find_all_in_one(state);
    }

    /// The models plugged in whose profile drives Prisme's channel faders or crossfader: they
    /// have no mixer of their own (a DDJ-SB2). Kept where the routing reads them: one plugged in
    /// or out moves the mix to Prisme or back, whatever sound card plays.
    fn find_all_in_one(&self, state: &AppState) {
        let library = controller_profiles::current();
        let setup = self.setup();
        let found: Vec<String> = lock(&self.plugged)
            .iter()
            .filter_map(|name| library.chosen(name, setup.profile(name)))
            .filter(|known| known.model.mixes_in_software())
            .map(|known| known.model.name.clone())
            .collect();
        self.find_plugged(state, &library);
        let changed = *lock(&state.all_in_one) != found;
        if !changed {
            return;
        }
        *lock(&state.all_in_one) = found;
        state.moved(Section::Routing);
        if let Err(e) = crate::actions::mixer::route(state) {
            warn!("the mix not moved for the controllers plugged in: {e}");
        }
    }

    /// The controllers plugged in, as the connections have them: where they come with a sound card,
    /// they are one device with it.
    fn find_plugged(&self, state: &AppState, library: &controller_profiles::Library) {
        let setup = self.setup();
        let plugged: Vec<Plugged> = lock(&self.plugged)
            .iter()
            .filter_map(|port| {
                let known = library.chosen(port, setup.profile(port))?;
                Some(Plugged {
                    controller: prisme_rig::Controller {
                        port: port.clone(),
                        model: known.model.name.clone(),
                        mixes_in_software: known.model.mixes_in_software(),
                    },
                    ports: known.model.ports.clone(),
                })
            })
            .collect();
        if *lock(&state.rig_controllers) != plugged {
            *lock(&state.rig_controllers) = plugged;
            state.rig_forget_devices();
            state.moved(Section::Rig);
        }
    }

    /// The controllers plugged in when last looked for, and those in use that are not. One in
    /// use is listed as it was saved, on the port it opens on (see [`port_of`]): Windows numbers
    /// a controller anew on another USB port.
    pub(super) fn listed(&self) -> ControllersDto {
        let ports = lock(&self.plugged).clone();
        let setup = self.setup();
        let mut plugged = ports.clone();
        let mut missing = Vec::new();
        let mut taken: Vec<String> = Vec::new();
        for saved in in_order(&setup.in_use(), &ports) {
            match port_of(&ports, &saved, &taken) {
                Some(at) => {
                    taken.push(ports[at].clone());
                    plugged[at] = saved;
                }
                None => missing.push(saved),
            }
        }
        let library = controller_profiles::current();
        let dto = |name: String, plugged: bool| {
            let known = library.chosen(&name, setup.profile(&name));
            let models = known.map(|k| &k.file) == library.of(&name).map(|k| &k.file);
            let (enabled, hid) = (setup.uses(&name), hid::ids_of(&name).is_some());
            ControllerDto {
                listed: !hid || known.is_some() || enabled,
                can_export: enabled && plugged,
                enabled,
                profile: known.map(|k| k.model.name.clone()),
                profile_file: known.map(|k| k.file.clone()),
                offered: library
                    .offered(&name)
                    .into_iter()
                    .map(|k| OfferedProfileDto { file: k.file.clone(), name: k.model.name.clone() })
                    .collect(),
                verified: known.is_some_and(|k| k.model.verified),
                profile_source: known.map(|k| k.source),
                replaces: library.replaced_on(&name).filter(|_| models).map(|k| k.model.name.clone()),
                export_file: controller_profiles::file_name(&self.model_name(&name)),
                name,
                plugged,
            }
        };
        let controllers: Vec<ControllerDto> = plugged
            .into_iter()
            .map(|n| dto(n, true))
            .chain(missing.into_iter().map(|n| dto(n, false)))
            .collect();
        ControllersDto { can_learn: controllers.iter().any(|c| c.can_export), controllers }
    }

    /// What drives what: the profiles of the controllers in use, and what was learnt.
    #[cfg(test)]
    pub(super) fn mappings(&self) -> Mappings {
        lock(&self.mappings).clone()
    }

    /// The DJ chose not to use the controller on `device`: it is not offered again.
    pub fn decline(&self, device: &str) {
        self.save(|s| s.device(device).used = Use::Never);
    }

    pub fn set_enabled(&self, app: &AppHandle, device: &str, enabled: bool) -> AppResult<()> {
        if enabled {
            self.open(app, device)?;
        } else {
            self.close(device);
            self.let_go(app, device);
        }
        // turned off, it is not taken again by itself when plugged in
        self.save(|s| s.device(device).used = if enabled { Use::Always } else { Use::Never });
        // its profile's lights, now that it is among the controllers in use
        self.show_lights(app, device);
        Ok(())
    }

    /// Drives `device` by `file`, one of the profiles offered for it, and keeps the choice for it.
    /// Open, it is opened again: the new profile's messages go and its lights show.
    pub fn choose_profile(&self, app: &AppHandle, device: &str, file: &str) -> AppResult<()> {
        let library = controller_profiles::current();
        if !library.offered(device).iter().any(|k| k.file == file) {
            return Err(AppError::Other(format!("{file} is no profile for {device}")));
        }
        let model = library.of(device).is_some_and(|k| k.file == file);
        let open = lock(&self.connections).iter().any(|c| c.device == device);
        if open {
            self.close(device);
            self.let_go(app, device);
        }
        self.save(|s| s.device(device).profile = (!model).then(|| file.to_owned()));
        if open {
            self.open(app, device)?;
        }
        Ok(())
    }

    /// Changes how the control of `target` on `device` is read (an encoder's steps). A
    /// control of a profile becomes the DJ's own, read that way.
    pub fn set_encoding(&self, device: &str, target: &str, encoding: Encoding) {
        let of_target = |m: &&Mapping| m.device == device && m.target == target;
        let profiled: Vec<Mapping> = lock(&self.mappings).all().iter().filter(of_target).cloned().collect();
        self.save(|s| {
            s.change_learnt(device, |learnt| {
                if !learnt.all().iter().any(|m| of_target(&m)) {
                    // each of the profile's controls of the action, as many as it has
                    for mapping in profiled {
                        learnt.learn_another(mapping);
                    }
                }
                learnt.set_encoding(device, target, encoding);
            })
        });
    }

    pub fn remember_clock_output(&self, name: Option<String>) {
        self.save(|s| s.clock_output = name);
    }

    /// Takes `target` off `device`: neither what was learnt nor its profile drives it there.
    pub fn forget(&self, device: &str, target: &str) {
        self.save(|s| {
            s.change_learnt(device, |learnt| learnt.forget(device, target));
            let off = &mut s.device(device).off;
            if !off.iter().any(|t| t == target) {
                off.push(target.to_owned());
            }
        });
    }

    pub(super) fn save(&self, change: impl FnOnce(&mut ControllerSetup)) {
        self.setup.update(change);
        self.layer();
    }

    /// Lays what was learnt over the profiles of the controllers in use.
    pub(super) fn layer(&self) {
        let library = controller_profiles::current();
        let layered = self.setup.read(|s| {
            let profiled: Vec<Mapping> = s
                .in_use()
                .iter()
                .filter_map(|device| {
                    Some(
                        library.chosen(device, s.profile(device))?.model.mappings(device).collect::<Vec<_>>(),
                    )
                })
                .flatten()
                .collect();
            let off = |m: &Mapping| {
                s.devices.get(&m.device).is_some_and(|d| d.off.iter().any(|t| t == m.target.as_str()))
            };
            Mappings::layered(profiled, &s.learnt(), off)
        });
        let mut fields: HashMap<String, BTreeSet<Field>> = HashMap::new();
        for m in layered.all() {
            for control in std::iter::once(m.control).chain(m.chord.as_ref().map(|c| c.with)) {
                if let Control::Hid(field) = control {
                    fields.entry(m.device.clone()).or_default().insert(field);
                }
            }
        }
        *lock(&self.mappings) = layered;
        *lock(&self.hid_fields) =
            fields.into_iter().map(|(device, fields)| (device, Arc::new(fields))).collect();
    }
}

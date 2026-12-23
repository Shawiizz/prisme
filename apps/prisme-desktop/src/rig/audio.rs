//! The rig as the audio is started: the devices to open, and the cables the engine takes.

use crate::dev_startup;
use crate::dto::{AudioSettings, DeviceChoice};
use crate::state::{lock, AppState, Section};
use prisme_actions::switch::LiveSource;
use prisme_engine::{Command, MAX_DECKS};
use prisme_rig::{plan, Handle, Plan};
use tracing::warn;

fn choice(handle: &Handle) -> DeviceChoice {
    DeviceChoice { id: handle.id.clone(), name: handle.name.clone() }
}

/// What the audio opens for `plan`: its first device to play on, and the first to come in by.
/// A device the system plays on by default has no handle: it is the default one that is opened.
pub fn settings_of(plan: &Plan, simulate: bool) -> AudioSettings {
    let output = plan.outputs.first();
    let input = plan.inputs.first();
    let backend = output.or(input).map(|e| e.driver.backend).unwrap_or_default();
    AudioSettings {
        backend,
        output: output.and_then(|e| e.driver.output.as_ref()).map(choice),
        input: input.and_then(|e| e.driver.input.as_ref()).map(choice),
        simulate: simulate || plan.simulated || dev_startup::simulate_requested(),
        buffer_frames: output.or(input).and_then(|e| e.buffer_frames),
    }
}

/// The plan reduced to what the audio can open now: one device to play on, one to come in by,
/// on the same driver, and one device when the driver reaches one for both.
pub fn openable(plan: Plan) -> Plan {
    let plan = plan.limited(1, 1);
    let (Some(output), Some(input)) = (plan.outputs.first(), plan.inputs.first()) else { return plan };
    let apart = output.driver.backend != input.driver.backend
        || output.driver.backend.one_device() && output.device != input.device;
    if apart {
        plan.limited(1, 0)
    } else {
        plan
    }
}

impl AppState {
    /// The plan of the rig on the devices plugged in, as the audio opens it.
    pub fn rig_plan(&self) -> Plan {
        let devices = self.rig_devices();
        let ctx = self.rig_context();
        openable(plan(&self.rig(), &devices, ctx))
    }

    /// What the audio opens for the rig now.
    pub fn rig_settings(&self) -> AudioSettings {
        settings_of(&self.rig_plan(), false)
    }

    /// Puts the cables of `plan` on the audio running, which opens the devices of the plan: the
    /// engine takes them as it plays.
    pub fn rewire(&self, plan: Plan) {
        let resolved = plan.resolve_whole();
        let mut commands = vec![Command::SetRouting { routing: resolved.routing }];
        commands.extend(
            (0..MAX_DECKS).map(|deck| Command::SetDeckInput { deck, first: resolved.deck_inputs[deck] }),
        );
        for source in LiveSource::ALL {
            let channels = match source {
                LiveSource::Mic => resolved.mic,
                LiveSource::Aux => resolved.aux,
            };
            commands.push(Command::SetLiveInput { source: prisme_actions::engine_live(source), channels });
        }
        let layout = {
            let mut session = lock(&self.session);
            let Some(session) = session.as_mut() else { return };
            session.plan = plan;
            session.resolved = resolved;
            session.layout()
        };
        for command in commands {
            if let Err(e) = self.send_if_running(command) {
                warn!("the engine was not told its cables: {e}");
                break;
            }
        }
        self.share_turntable_records(&layout);
        for section in [Section::Routing, Section::Decks, Section::Audio, Section::Rig] {
            self.moved(section);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use prisme_audio_io::Backend;
    use prisme_rig::{Context, Controller, Device, DeviceKey, Driver, Rig, Sink, Source, Span};

    const TWO: Context = Context { decks: 2, mobile: false };

    fn device(name: &str, backend: Backend, outputs: u16, inputs: u16) -> Device {
        let handle = |side: &str| Handle { id: format!("{name}-{side}"), name: name.into() };
        Device {
            key: DeviceKey::new(name),
            name: name.into(),
            drivers: vec![Driver {
                backend,
                output: (outputs > 0).then(|| handle("out")),
                input: (inputs > 0).then(|| handle("in")),
                outputs,
                inputs,
                sample_rate: 48_000,
                buffer_range: None,
            }],
            controller: None::<Controller>,
            is_default: false,
        }
    }

    fn planned(rig: &Rig, devices: &[Device]) -> Plan {
        openable(plan(rig, devices, TWO))
    }

    #[test]
    fn a_device_is_opened_as_it_is_named_and_the_default_one_by_nothing() {
        let umc = device("UMC", Backend::Wasapi, 4, 4);
        let mut rig = Rig::default();
        rig.turntables_on(&umc, TWO);
        rig.autowire(std::slice::from_ref(&umc), TWO);
        let settings = settings_of(&planned(&rig, std::slice::from_ref(&umc)), false);
        assert_eq!(settings.backend, Backend::Wasapi);
        assert_eq!(settings.output.as_ref().map(|d| d.id.as_str()), Some("UMC-out"));
        assert_eq!(settings.input.as_ref().map(|d| d.id.as_str()), Some("UMC-in"));
        let mut speakers = device("Speakers", Backend::Wasapi, 2, 0);
        speakers.drivers[0].output = None;
        let mut rig = Rig::default();
        rig.autowire(std::slice::from_ref(&speakers), TWO);
        assert_eq!(
            settings_of(&planned(&rig, std::slice::from_ref(&speakers)), false),
            AudioSettings::default()
        );
    }

    #[test]
    fn a_second_device_or_another_driver_for_the_inputs_waits() {
        let flx4 = device("FLX4", Backend::Wasapi, 4, 0);
        let umc = device("UMC", Backend::Asio, 4, 4);
        let devices = [flx4, umc];
        let mut rig = Rig::default();
        rig.connect(Source::Master, Sink::Output { device: DeviceKey::new("FLX4"), span: Span::pair(0) }, 2)
            .unwrap();
        rig.connect(
            Source::Input { device: DeviceKey::new("UMC"), span: Span::pair(0) },
            Sink::Turntable { deck: 0 },
            2,
        )
        .unwrap();
        let plan = planned(&rig, &devices);
        assert_eq!((plan.outputs.len(), plan.inputs.len()), (1, 0), "an ASIO input with a WASAPI output");
        assert_eq!(plan.problems.len(), 1);
    }

    #[test]
    fn an_asio_interface_is_one_device_for_both_directions() {
        let mut umc = device("UMC", Backend::Asio, 4, 4);
        umc.drivers[0].input = umc.drivers[0].output.clone();
        let mut rig = Rig::default();
        rig.turntables_on(&umc, TWO);
        rig.autowire(std::slice::from_ref(&umc), TWO);
        let plan = planned(&rig, std::slice::from_ref(&umc));
        assert_eq!((plan.outputs.len(), plan.inputs.len()), (1, 1));
        let settings = settings_of(&plan, false);
        assert_eq!(settings.output, settings.input);
    }
}

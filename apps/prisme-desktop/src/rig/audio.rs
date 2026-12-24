//! The rig as the audio is started: the devices to open, and the cables the engine takes.

use crate::dev_startup;
use crate::dto::{AudioSettings, DeviceChoice, Opened};
use crate::state::{lock, AppState, Section};
use prisme_actions::switch::LiveSource;
use prisme_audio_io::{check_settings, DeviceRef, Endpoint, MultiSettings};
use prisme_engine::{Command, MAX_DECKS};
use prisme_rig::{plan, Context, Device, DeviceKey, Endpoint as Planned, Handle, Plan, Problem, Rig};
use tracing::warn;

fn choice(handle: &Handle) -> DeviceChoice {
    DeviceChoice { id: handle.id.clone(), name: handle.name.clone() }
}

/// The device of `endpoint` as the audio opens it, for its outputs or its inputs. A device the
/// system plays on by default has no handle: it is the default one that is opened.
fn opened(endpoint: &Planned, output: bool) -> Opened {
    let handle = if output { endpoint.driver.output.as_ref() } else { endpoint.driver.input.as_ref() };
    Opened {
        backend: endpoint.driver.backend,
        device: handle.map(choice),
        buffer_frames: endpoint.buffer_frames,
    }
}

/// What the audio opens for `plan`: the devices it plays on and comes in by.
pub fn settings_of(plan: &Plan) -> AudioSettings {
    AudioSettings {
        outputs: plan.outputs.iter().map(|e| opened(e, true)).collect(),
        inputs: plan.inputs.iter().map(|e| opened(e, false)).collect(),
        simulate: plan.simulated,
    }
}

/// The plan reduced to what the audio can open together: the devices in the order of the plan,
/// each kept if the drivers allow it beside those kept before it (see
/// [`prisme_audio_io::check_settings`]). The simulated record is the only input.
pub fn openable(mut plan: Plan) -> Plan {
    plan.simulated |= dev_startup::simulate_requested();
    let mut kept = MultiSettings { outputs: Vec::new(), inputs: Vec::new() };
    // the system's default output plays when none is chosen
    let allowed = |kept: &MultiSettings| {
        let outputs = if kept.outputs.is_empty() { vec![Endpoint::default()] } else { kept.outputs.clone() };
        check_settings(&MultiSettings { outputs, inputs: kept.inputs.clone() }).is_ok()
    };
    let endpoint = |e: &Planned, output: bool| {
        let opened = opened(e, output);
        Endpoint {
            backend: opened.backend,
            device: opened.device.as_ref().map(DeviceRef::from),
            buffer_frames: opened.buffer_frames,
        }
    };
    let mut outputs = Vec::new();
    for e in &plan.outputs {
        kept.outputs.push(endpoint(e, true));
        let fits = allowed(&kept);
        if !fits {
            kept.outputs.pop();
        }
        outputs.push(fits);
    }
    let mut inputs = Vec::new();
    for e in &plan.inputs {
        kept.inputs.push(endpoint(e, false));
        let fits = !plan.simulated && allowed(&kept);
        if !fits {
            kept.inputs.pop();
        }
        inputs.push(fits);
    }
    plan.retaining(&outputs, &inputs)
}

/// The devices `plan` cannot open beside the others.
fn left_out(plan: &Plan) -> Vec<&DeviceKey> {
    let unused = |p: &'_ Problem| matches!(p, Problem::Unused { .. });
    plan.problems.iter().filter(|p| unused(p)).map(Problem::device).collect()
}

/// The plan of `rig` on `devices`, as the audio can open them together. The cards Prisme reaches by
/// their maker's driver take the system's where more of them open so: one ASIO driver loads at a
/// time.
fn together(rig: &Rig, mut devices: Vec<Device>, ctx: Context) -> Plan {
    let mut best = openable(plan(rig, &devices, ctx));
    // the cards left out first, else those they are left out for
    for only_those_left in [true, false] {
        let left = left_out(&best);
        let mut others = devices.clone();
        let gives_way = |d: &&mut Device| {
            rig.setup_of(&d.key).driver.is_none() && (!only_those_left || left.contains(&&d.key))
        };
        others.iter_mut().filter(gives_way).for_each(Device::prefer_the_systems);
        let plan = openable(plan(rig, &others, ctx));
        if left_out(&plan).len() < left.len() {
            (devices, best) = (others, plan);
        }
    }
    best
}

impl AppState {
    /// The plan of the rig on the devices plugged in, as the audio opens it: without the devices
    /// that refused to open beside the others.
    pub fn rig_plan(&self) -> Plan {
        let plan = together(&self.rig(), self.rig_devices(), self.rig_context());
        match &lock(&self.refused).together {
            Some((asked, opened)) if *asked == settings_of(&plan) => plan.on_the_devices_of(opened),
            _ => plan,
        }
    }

    /// What the audio opens for the rig now.
    pub fn rig_settings(&self) -> AudioSettings {
        settings_of(&self.rig_plan())
    }

    /// Puts the cables of `plan` on the audio running, which opens the devices of the plan: the
    /// engine takes them as it plays.
    pub fn rewire(&self, plan: Plan) {
        self.follow_headphones(&plan);
        let (resolved, layout) = {
            let mut session = lock(&self.session);
            let Some(session) = session.as_mut() else { return };
            session.resolved = plan.resolve(&session.format.outputs, &session.format.inputs);
            session.plan = plan;
            (session.resolved, session.layout())
        };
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
    use prisme_rig::{Controller, Driver, Setup, Sink, Source, Span};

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
            built_in: false,
        }
    }

    fn planned(rig: &Rig, devices: &[Device]) -> Plan {
        openable(plan(rig, devices, TWO))
    }

    fn ids(opened: &[Opened]) -> Vec<Option<&str>> {
        opened.iter().map(|o| o.device.as_ref().map(|d| d.id.as_str())).collect()
    }

    #[test]
    fn a_device_is_opened_as_it_is_named_and_the_default_one_by_nothing() {
        let umc = device("UMC", Backend::SYSTEM, 4, 4);
        let mut rig = Rig::default();
        rig.autowire(std::slice::from_ref(&umc), TWO);
        let settings = settings_of(&planned(&rig, std::slice::from_ref(&umc)));
        assert_eq!(settings.backend(), Backend::SYSTEM);
        assert_eq!(ids(&settings.outputs), [Some("UMC-out")]);
        assert_eq!(ids(&settings.inputs), [Some("UMC-in")], "it comes into the decks");
        let mut speakers = device("Speakers", Backend::SYSTEM, 2, 0);
        speakers.drivers[0].output = None;
        let mut rig = Rig::default();
        rig.autowire(std::slice::from_ref(&speakers), TWO);
        let settings = settings_of(&planned(&rig, std::slice::from_ref(&speakers)));
        assert_eq!(ids(&settings.outputs), [None]);
        assert!(settings.plays_on_the_default() && settings.inputs.is_empty());
    }

    #[test]
    fn a_controller_for_the_sound_and_an_interface_for_the_decks_inputs_open_together() {
        let flx4 = device("FLX4", Backend::Wasapi, 4, 0);
        let umc = device("UMC", Backend::Asio, 4, 4);
        let devices = [flx4, umc];
        let mut rig = Rig::default();
        rig.connect(Source::Master, Sink::Output { device: DeviceKey::new("FLX4"), span: Span::pair(0) }, 2)
            .unwrap();
        rig.connect(
            Source::Input { device: DeviceKey::new("UMC"), span: Span::pair(0) },
            Sink::Deck { deck: 0 },
            2,
        )
        .unwrap();
        let plan = planned(&rig, &devices);
        assert_eq!((plan.outputs.len(), plan.inputs.len()), (1, 1), "an ASIO input with a WASAPI output");
        assert!(plan.problems.is_empty());
        let settings = settings_of(&plan);
        assert_eq!(settings.backend(), Backend::Wasapi, "the sound's device calls the engine");
        assert_eq!(settings.inputs[0].backend, Backend::Asio);
    }

    #[test]
    fn two_interfaces_play_together_unless_their_driver_holds_one_alone() {
        let mut rig = Rig::default();
        let out =
            |device: &str, pair| Sink::Output { device: DeviceKey::new(device), span: Span::pair(pair) };
        rig.connect(Source::Master, out("A", 0), 2).unwrap();
        rig.connect(Source::Deck { deck: 1 }, out("B", 0), 2).unwrap();
        let wasapi = [device("A", Backend::Wasapi, 2, 0), device("B", Backend::Wasapi, 2, 0)];
        let plan = planned(&rig, &wasapi);
        assert_eq!(plan.outputs.len(), 2);
        assert!(plan.problems.is_empty());
        let asio = [device("A", Backend::Asio, 2, 0), device("B", Backend::Asio, 2, 0)];
        let plan = planned(&rig, &asio);
        assert_eq!(plan.outputs.len(), 1, "one ASIO driver at a time");
        assert_eq!(plan.problems, [Problem::Unused { device: DeviceKey::new("B"), name: "B".into() }]);
        let usb = [device("A", Backend::Usb, 2, 0), device("B", Backend::Wasapi, 2, 0)];
        assert_eq!(planned(&rig, &usb).outputs.len(), 1, "a USB card is opened alone");
    }

    #[test]
    fn one_card_takes_its_makers_driver_where_two_cannot_both() {
        let card = |name: &str| {
            let mut card = device(name, Backend::Asio, 4, 0);
            card.drivers.extend(device(name, Backend::SYSTEM, 4, 0).drivers);
            card
        };
        let out = |device: &str| Sink::Output { device: DeviceKey::new(device), span: Span::pair(0) };
        let mut rig = Rig::default();
        rig.connect(Source::Master, out("A"), 2).unwrap();
        let drivers = |rig: &Rig| {
            let plan = together(rig, vec![card("A"), card("B")], TWO);
            assert!(plan.problems.is_empty());
            plan.outputs.iter().map(|e| e.driver.backend).collect::<Vec<_>>()
        };
        assert_eq!(drivers(&rig), [Backend::Asio]);
        rig.connect(Source::Booth, out("B"), 2).unwrap();
        assert_eq!(drivers(&rig), [Backend::Asio, Backend::SYSTEM]);
        rig.setups.insert(DeviceKey::new("B"), Setup { driver: Some(Backend::Asio), buffer_frames: None });
        assert_eq!(drivers(&rig), [Backend::SYSTEM, Backend::Asio], "the DJ chose it for the second");
        rig.setups.insert(DeviceKey::new("A"), Setup { driver: Some(Backend::Asio), buffer_frames: None });
        let plan = together(&rig, vec![card("A"), card("B")], TWO);
        assert_eq!(plan.outputs.len(), 1, "and for both: one is left out");
        assert_eq!(plan.outputs[0].driver.backend, Backend::Asio);
    }

    #[test]
    fn the_simulated_record_leaves_no_input_to_open() {
        let umc = device("UMC", Backend::Wasapi, 4, 4);
        let mut rig = Rig::default();
        rig.autowire(std::slice::from_ref(&umc), TWO);
        rig.connect(Source::Simulated, Sink::Deck { deck: 0 }, 2).unwrap();
        let plan = planned(&rig, std::slice::from_ref(&umc));
        assert!(plan.inputs.is_empty() && plan.simulated);
        assert!(settings_of(&plan).simulate);
        assert!(plan.problems.is_empty(), "the card still plays");
    }

    #[test]
    fn an_asio_interface_is_one_device_for_both_directions() {
        let mut umc = device("UMC", Backend::Asio, 4, 4);
        umc.drivers[0].input = umc.drivers[0].output.clone();
        let mut rig = Rig::default();
        rig.autowire(std::slice::from_ref(&umc), TWO);
        let plan = planned(&rig, std::slice::from_ref(&umc));
        assert_eq!((plan.outputs.len(), plan.inputs.len()), (1, 1));
        let settings = settings_of(&plan);
        assert_eq!(settings.outputs[0].device, settings.inputs[0].device);
    }
}

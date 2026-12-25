//! The rig as the audio is started: the devices to open, and the cables the engine takes.

use crate::dev_startup;
use crate::dto::{AudioSettings, DeviceChoice, Opened};
use crate::state::{lock, AppState, Section};
use prisme_actions::switch::LiveSource;
use prisme_audio_io::{
    check_settings, default_output, is_silenced, Backend, DeviceRef, Endpoint, MultiSettings,
};
use prisme_engine::{Command, MAX_DECKS};
use prisme_rig::{plan, Device, DeviceKey, Endpoint as Planned, Plan, Problem, Rig};
use tracing::warn;

/// `endpoint` as the audio opens it. What the system plays on by default has no handle: it is the
/// default one that is opened.
fn opened(endpoint: &Planned) -> Opened {
    let choice = |h: &prisme_rig::Handle| DeviceChoice { id: h.id.clone(), name: h.name.clone() };
    Opened {
        backend: endpoint.backend,
        device: endpoint.handle.as_ref().map(choice),
        buffer_frames: endpoint.buffer_frames,
    }
}

/// What the audio opens for `plan`: the devices it plays on and comes in by.
pub fn settings_of(plan: &Plan) -> AudioSettings {
    AudioSettings {
        outputs: plan.outputs.iter().map(opened).collect(),
        inputs: plan.inputs.iter().map(opened).collect(),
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
    let endpoint = |e: &Planned| {
        let opened = opened(e);
        Endpoint {
            backend: opened.backend,
            device: opened.device.as_ref().map(DeviceRef::from),
            buffer_frames: opened.buffer_frames,
        }
    };
    let mut outputs = Vec::new();
    for e in &plan.outputs {
        kept.outputs.push(endpoint(e));
        let fits = allowed(&kept);
        if !fits {
            kept.outputs.pop();
        }
        outputs.push(fits);
    }
    let mut inputs = Vec::new();
    for e in &plan.inputs {
        kept.inputs.push(endpoint(e));
        let fits = !plan.simulated && allowed(&kept);
        if !fits {
            kept.inputs.pop();
        }
        inputs.push(fits);
    }
    plan.retaining(&outputs, &inputs)
}

/// The devices `plan` cannot open, or not both ways, beside the others.
fn left_out(plan: &Plan) -> Vec<&DeviceKey> {
    let left = |p: &'_ Problem| matches!(p, Problem::Unused { .. } | Problem::Shut { .. });
    plan.problems.iter().filter(|p| left(p)).map(Problem::device).collect()
}

/// The plan of `rig` on `devices`, as the audio can open them together. The cards Prisme reaches by
/// their maker's driver take the system's where more of them open so: one ASIO driver loads at a
/// time.
fn together(rig: &Rig, mut devices: Vec<Device>, decks: usize) -> Plan {
    let mut best = openable(plan(rig, &devices, decks));
    // the cards left out first, else those they are left out for
    for only_those_left in [true, false] {
        let left = left_out(&best);
        let mut others = devices.clone();
        let gives_way = |d: &&mut Device| {
            rig.setup_of(&d.key).driver.is_none() && (!only_those_left || left.contains(&&d.key))
        };
        others.iter_mut().filter(gives_way).for_each(Device::prefer_the_systems);
        let plan = openable(plan(rig, &others, decks));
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
        let plan = together(&self.rig(), self.rig_devices(), self.decks_in_use());
        match &lock(&self.refused).together {
            Some((asked, opened)) if *asked == settings_of(&plan) => plan.on_the_devices_of(opened),
            _ => plan,
        }
    }

    /// What the audio opens for the rig now.
    pub fn rig_settings(&self) -> AudioSettings {
        settings_of(&self.rig_plan())
    }

    /// Has the page show which of the devices `plan` plays on the system keeps silent.
    pub fn follow_volumes(&self, plan: &Plan) {
        let silenced = |e: &&Planned| {
            let output = match &e.handle {
                Some(handle) => Some(handle.id.clone()),
                None => default_output().map(|d| d.id),
            };
            e.backend == Backend::SYSTEM && output.is_some_and(|id| is_silenced(&id))
        };
        self.silenced.set(plan.outputs.iter().filter(silenced).map(|e| e.device.clone()).collect());
    }

    /// Puts the cables of `plan` on the audio running, which opens the devices of the plan: the
    /// engine takes them as it plays.
    pub fn rewire(&self, plan: Plan) {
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
    use prisme_rig::testing::{card, driver, stream};
    use prisme_rig::{Sink, Source, Span};

    /// A card reached by `backend` alone.
    fn by(backend: Backend, name: &str, outputs: u16, inputs: u16) -> Device {
        let mut device = card(name, outputs, inputs);
        device.drivers[0].backend = backend;
        device
    }

    fn rig(cables: impl IntoIterator<Item = (Source, Sink)>) -> Rig {
        let mut rig = Rig::default();
        for (from, to) in cables {
            rig.connect(from, to, 2).unwrap();
        }
        rig
    }

    fn out(device: &str) -> Sink {
        Sink::Output { device: DeviceKey::new(device), span: Span::pair(0) }
    }

    fn input(device: &str) -> Source {
        Source::Input { device: DeviceKey::new(device), span: Span::pair(0) }
    }

    fn planned(rig: &Rig, devices: &[Device]) -> Plan {
        openable(plan(rig, devices, 2))
    }

    fn names(opened: &[Opened]) -> Vec<Option<&str>> {
        opened.iter().map(|o| o.device.as_ref().map(|d| d.name.as_str())).collect()
    }

    #[test]
    fn a_device_is_opened_as_it_is_named_and_the_default_one_by_nothing() {
        let umc = [card("UMC", 4, 4)];
        let both = rig([(Source::Master, out("UMC")), (input("UMC"), Sink::Deck { deck: 0 })]);
        let settings = settings_of(&planned(&both, &umc));
        assert_eq!(
            (names(&settings.outputs), names(&settings.inputs)),
            (vec![Some("UMC")], vec![Some("UMC")])
        );
        let mut phone = card("Phone", 2, 0);
        phone.drivers[0].outputs[0].handle = None;
        let settings = settings_of(&planned(&rig([(Source::Master, out("Phone"))]), &[phone]));
        assert_eq!(names(&settings.outputs), [None]);
        assert!(settings.plays_on_the_default() && settings.inputs.is_empty());
        assert!(settings_of(&planned(&Rig::default(), &umc)).outputs.is_empty(), "nothing asks for it");
    }

    #[test]
    fn a_controller_for_the_sound_and_an_interface_for_the_records_open_together() {
        let devices = [by(Backend::Wasapi, "FLX4", 4, 0), by(Backend::Asio, "UMC", 4, 4)];
        let rig = rig([(Source::Master, out("FLX4")), (input("UMC"), Sink::Deck { deck: 0 })]);
        let plan = planned(&rig, &devices);
        assert_eq!((plan.outputs.len(), plan.inputs.len()), (1, 1), "an ASIO input with a WASAPI output");
        assert!(plan.problems.is_empty());
        let settings = settings_of(&plan);
        assert_eq!(settings.backend(), Backend::Wasapi, "the sound's device calls the engine");
        assert_eq!(settings.inputs[0].backend, Backend::Asio);
    }

    #[test]
    fn two_cards_play_together_unless_their_driver_holds_one_alone() {
        let rig = rig([(Source::Master, out("A")), (Source::Headphones, out("B"))]);
        let on = |a: Backend, b: Backend| planned(&rig, &[by(a, "A", 2, 0), by(b, "B", 2, 0)]);
        let both = on(Backend::Wasapi, Backend::Wasapi);
        assert_eq!((both.outputs.len(), both.problems.len()), (2, 0));
        let one = on(Backend::Asio, Backend::Asio);
        assert_eq!(one.outputs.len(), 1, "one ASIO driver at a time");
        assert_eq!(one.problems, [Problem::Unused { device: DeviceKey::new("B"), name: "B".into() }]);
        assert_eq!(on(Backend::Usb, Backend::Wasapi).outputs.len(), 1, "a USB card is opened alone");
    }

    #[test]
    fn one_card_takes_its_makers_driver_where_two_cannot_both() {
        let cards = || {
            ["A", "B"].map(|name| {
                let mut card = card(name, 4, 0);
                let mut makers = driver(Backend::Asio, 4, 0);
                makers.outputs = vec![stream(&format!("{name} ASIO"), 4)];
                card.drivers.insert(0, makers);
                card
            })
        };
        let backends = |rig: &Rig| {
            let plan = together(rig, cards().into(), 2);
            assert!(plan.problems.is_empty());
            plan.outputs.iter().map(|e| e.backend).collect::<Vec<_>>()
        };
        let mut rig = rig([(Source::Master, out("A"))]);
        assert_eq!(backends(&rig), [Backend::Asio]);
        rig.connect(Source::Booth, out("B"), 2).unwrap();
        assert_eq!(backends(&rig), [Backend::Asio, Backend::SYSTEM]);
        rig.set_driver(&DeviceKey::new("B"), Some(Backend::Asio));
        assert_eq!(backends(&rig), [Backend::SYSTEM, Backend::Asio], "the DJ chose it for the second");
        rig.set_driver(&DeviceKey::new("A"), Some(Backend::Asio));
        let plan = together(&rig, cards().into(), 2);
        assert_eq!(plan.outputs.len(), 1, "and for both: one is left out");
        assert_eq!(plan.outputs[0].backend, Backend::Asio);
    }

    #[test]
    fn the_simulated_record_leaves_no_input_to_open() {
        let rig = rig([
            (Source::Master, out("UMC")),
            (input("UMC"), Sink::Mic),
            (Source::Simulated, Sink::Deck { deck: 0 }),
        ]);
        let plan = planned(&rig, &[card("UMC", 4, 4)]);
        assert!(plan.inputs.is_empty() && plan.simulated && settings_of(&plan).simulate);
        assert_eq!(plan.outputs.len(), 1, "the card still plays");
    }
}

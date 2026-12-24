//! The rig as the audio needs it: the devices to open, and where each thing plays and comes in.

use crate::auto::Context;
use crate::device::{Device, DeviceKey, Driver, Setup};
use crate::ports::{Sink, Source, Span};
use crate::rig::Rig;
use prisme_audio_io::Side;
use prisme_engine::{DeckRoute, InputChannels, OutputRouting, Pairs, MAX_DECKS};
use serde::Serialize;

/// A device to open, for its outputs or its inputs.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(rename = "RigEndpoint"))]
pub struct Endpoint {
    pub device: DeviceKey,
    pub name: String,
    /// The driver it is opened with.
    pub driver: Driver,
    /// The period asked of it, in frames.
    pub buffer_frames: Option<u32>,
    /// How many channels it has on this side.
    pub channels: usize,
}

/// Channels on an endpoint: where, among the endpoints of a side, and the first one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Slot {
    pub endpoint: usize,
    pub first: usize,
}

impl Slot {
    /// Where `channels` channels from it on fall among those of `sides`, if its device was opened
    /// with them.
    fn among(self, sides: &[Side], channels: usize) -> Option<usize> {
        let side = sides.get(self.endpoint)?;
        (self.first + channels <= side.channels).then_some(side.offset + self.first)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DeckWiring {
    pub mixer: bool,
    pub direct: Vec<Slot>,
}

/// What each thing plays on and comes in by, as slots of the endpoints.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Wiring {
    pub decks: [DeckWiring; MAX_DECKS],
    pub master: Vec<Slot>,
    pub headphones: Vec<Slot>,
    pub booth: Vec<Slot>,
    /// What comes into each deck.
    pub inputs: [Option<Slot>; MAX_DECKS],
    pub mic: Option<(Slot, bool)>,
    pub aux: Option<(Slot, bool)>,
    /// The inputs recorded in place of the master.
    pub record: Option<Slot>,
}

/// What is wrong with a cable.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(rename = "RigProblem"))]
pub enum Problem {
    /// It goes to a device that is not plugged in.
    Absent { device: DeviceKey, name: String },
    /// It goes to channels the device does not have, with the driver it is opened with.
    Beyond { device: DeviceKey, name: String },
    /// It goes to a device beyond those that can be played on, or come in by, at once.
    Unused { device: DeviceKey, name: String },
}

impl Problem {
    pub fn device(&self) -> &DeviceKey {
        match self {
            Problem::Absent { device, .. }
            | Problem::Beyond { device, .. }
            | Problem::Unused { device, .. } => device,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Plan {
    /// The devices to play on, the one the master is on first.
    pub outputs: Vec<Endpoint>,
    /// The devices to come in by.
    pub inputs: Vec<Endpoint>,
    pub wiring: Wiring,
    /// The devices that mix the cue and the master themselves in the headphones plugged into them.
    pub mixing: Vec<DeviceKey>,
    /// The record that drives deck A is the one Prisme plays itself.
    pub simulated: bool,
    pub problems: Vec<Problem>,
    /// The device the audience should hear, while none of those it could is there: the sound plays
    /// on what the system plays on by default, and `outputs` is empty.
    pub missing: Option<String>,
    /// How many decks there are.
    pub decks: usize,
}

/// The routing and the inputs as the engine takes them, the channels of the devices put one after
/// the other.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Resolved {
    pub routing: OutputRouting,
    pub deck_inputs: [Option<usize>; MAX_DECKS],
    pub mic: Option<InputChannels>,
    pub aux: Option<InputChannels>,
    /// The first of the two inputs recorded in place of the master.
    pub record: Option<usize>,
}

impl Plan {
    /// Whether `other` opens the same devices, the same way: nothing but the cables between the
    /// ports differs, which the engine takes while it runs.
    pub fn same_devices(&self, other: &Self) -> bool {
        self.outputs == other.outputs && self.inputs == other.inputs && self.simulated == other.simulated
    }

    /// Whether the headphones are mixed by what they are plugged into: it plays the cue and the
    /// master, and mixes them itself.
    pub fn headphones_mixed(&self) -> bool {
        let Wiring { master, headphones, .. } = &self.wiring;
        let mixed = |slot: &Slot| {
            self.mixing.contains(&self.outputs[slot.endpoint].device)
                && master.iter().any(|m| m.endpoint == slot.endpoint)
        };
        !headphones.is_empty() && headphones.iter().all(mixed)
    }

    /// The plan for an audio that plays on at most `outputs` devices and comes in by at most
    /// `inputs`: the devices after them are not opened, and what is cabled to them waits.
    pub fn limited(self, outputs: usize, inputs: usize) -> Self {
        let mask = |len: usize, kept: usize| (0..len).map(|i| i < kept).collect::<Vec<_>>();
        let (outs, ins) = (mask(self.outputs.len(), outputs), mask(self.inputs.len(), inputs));
        self.retaining(&outs, &ins)
    }

    /// The plan, then what is left of it for an audio that could not open all its devices: without
    /// those that only come in, then on the first one alone, both ways then only to play.
    pub fn fewer(&self) -> Vec<Self> {
        let plays_on = |e: &Endpoint| self.outputs.iter().any(|o| o.device == e.device);
        let first = |e: &Endpoint| self.outputs.first().is_some_and(|o| o.device == e.device);
        let every = vec![true; self.outputs.len()];
        let inputs = |keep: &dyn Fn(&Endpoint) -> bool| self.inputs.iter().map(keep).collect::<Vec<_>>();
        let mut plans = vec![
            self.clone(),
            self.clone().retaining(&every, &inputs(&plays_on)),
            self.clone().limited(1, self.inputs.len()).retaining(&[true], &inputs(&first)),
            self.clone().limited(1, 0),
        ];
        plans.dedup_by(|b, a| a.same_devices(b));
        plans
    }

    /// The plan for an audio that opens only the devices `opened` has, each on the same side.
    pub fn on_the_devices_of(self, opened: &Self) -> Self {
        let kept = |mine: &[Endpoint], theirs: &[Endpoint]| {
            mine.iter().map(|e| theirs.iter().any(|o| o.device == e.device)).collect::<Vec<_>>()
        };
        let (outputs, inputs) = (kept(&self.outputs, &opened.outputs), kept(&self.inputs, &opened.inputs));
        self.retaining(&outputs, &inputs)
    }

    /// The plan for an audio that opens only the endpoints `outputs` and `inputs` keep (one flag
    /// each, in order): the others are not opened and what is cabled to them waits. A device
    /// left out on both sides is told apart as unused.
    pub fn retaining(mut self, outputs: &[bool], inputs: &[bool]) -> Self {
        let kept = |mask: &[bool], at: usize| mask.get(at).copied().unwrap_or(false);
        let moved = |mask: &[bool]| -> Vec<Option<usize>> {
            let mut next = 0;
            (0..mask.len())
                .map(|at| {
                    kept(mask, at).then(|| {
                        next += 1;
                        next - 1
                    })
                })
                .collect()
        };
        let (out_to, in_to) = (moved(outputs), moved(inputs));
        let split = |endpoints: Vec<Endpoint>, mask: &[bool]| {
            let (kept_endpoints, dropped): (Vec<_>, Vec<_>) =
                endpoints.into_iter().enumerate().partition(|(at, _)| kept(mask, *at));
            (
                kept_endpoints.into_iter().map(|(_, e)| e).collect::<Vec<_>>(),
                dropped.into_iter().map(|(_, e)| e).collect::<Vec<_>>(),
            )
        };
        let (kept_outputs, dropped_outputs) = split(std::mem::take(&mut self.outputs), outputs);
        let (kept_inputs, dropped_inputs) = split(std::mem::take(&mut self.inputs), inputs);
        for endpoint in dropped_outputs.into_iter().chain(dropped_inputs) {
            let used = kept_outputs.iter().chain(&kept_inputs).any(|e| e.device == endpoint.device);
            let problem = Problem::Unused { device: endpoint.device, name: endpoint.name };
            if !used && !self.problems.contains(&problem) {
                self.problems.push(problem);
            }
        }
        self.outputs = kept_outputs;
        self.inputs = kept_inputs;
        let slot = |to: &[Option<usize>], slot: Slot| {
            to.get(slot.endpoint).copied().flatten().map(|endpoint| Slot { endpoint, ..slot })
        };
        let wiring = &mut self.wiring;
        for deck in &mut wiring.decks {
            deck.direct = deck.direct.iter().filter_map(|s| slot(&out_to, *s)).collect();
        }
        for slots in [&mut wiring.master, &mut wiring.headphones, &mut wiring.booth] {
            *slots = slots.iter().filter_map(|s| slot(&out_to, *s)).collect();
        }
        for input in &mut wiring.inputs {
            *input = input.and_then(|s| slot(&in_to, s));
        }
        for live in [&mut wiring.mic, &mut wiring.aux] {
            *live = live.and_then(|(s, stereo)| slot(&in_to, s).map(|s| (s, stereo)));
        }
        wiring.record = wiring.record.and_then(|s| slot(&in_to, s));
        self
    }

    /// The wiring on the channels of the devices as they were opened, `outputs` and `inputs` being
    /// where those of each fall among all: what goes to a device that was not opened, or to
    /// channels it was opened without, is left out. With no device to play on, the software mixer
    /// on the system's default.
    pub fn resolve(&self, outputs: &[Side], inputs: &[Side]) -> Resolved {
        let pairs = |slots: &[Slot]| Pairs::of(slots.iter().filter_map(|s| s.among(outputs, 2)));
        let wiring = &self.wiring;
        let mut routing = OutputRouting::default();
        if !self.outputs.is_empty() {
            for (d, route) in routing.decks.iter_mut().enumerate().take(self.decks) {
                *route = DeckRoute { mixer: wiring.decks[d].mixer, direct: pairs(&wiring.decks[d].direct) };
            }
            routing.master = pairs(&wiring.master);
            routing.headphones = pairs(&wiring.headphones);
            routing.booth = pairs(&wiring.booth);
        }
        if self.simulated {
            // the engine's input is the simulated record alone
            return Resolved {
                routing,
                deck_inputs: std::array::from_fn(|d| (d == 0).then_some(0)),
                mic: None,
                aux: None,
                record: None,
            };
        }
        let input = |slot: Slot| slot.among(inputs, 2);
        let live = |(slot, stereo): (Slot, bool)| {
            Some(InputChannels { first: slot.among(inputs, 1 + usize::from(stereo))?, stereo })
        };
        Resolved {
            routing,
            deck_inputs: std::array::from_fn(|d| wiring.inputs[d].and_then(input)),
            mic: wiring.mic.and_then(live),
            aux: wiring.aux.and_then(live),
            record: wiring.record.and_then(input),
        }
    }
}

/// How the sources come, so that the master's device is the first one opened.
fn rank(source: &Source) -> u8 {
    match source {
        Source::Master => 0,
        Source::Headphones => 1,
        Source::Booth => 2,
        Source::Deck { .. } => 3,
        Source::Input { .. } | Source::Simulated => 4,
    }
}

struct Builder<'a> {
    rig: &'a Rig,
    devices: &'a [Device],
    plan: Plan,
}

impl Builder<'_> {
    fn name_of(&self, key: &DeviceKey) -> String {
        let known = self.rig.known.iter().find(|k| k.key == *key);
        known.map_or_else(|| key.to_string(), |k| k.name.clone())
    }

    fn device(&mut self, key: &DeviceKey) -> Option<&Device> {
        let found = self.devices.iter().find(|d| d.key == *key);
        if found.is_none() {
            let problem = Problem::Absent { device: key.clone(), name: self.name_of(key) };
            if !self.plan.problems.contains(&problem) {
                self.plan.problems.push(problem);
            }
        }
        found
    }

    /// The channels `span` of `key` as a slot of the outputs (`output`) or the inputs.
    fn slot(&mut self, key: &DeviceKey, span: Span, output: bool) -> Option<Slot> {
        let setup: Setup = self.rig.setup_of(key);
        let device = self.device(key)?;
        let driver = device.driver(setup.driver)?.clone();
        let (name, channels) =
            (device.title().to_owned(), if output { driver.outputs } else { driver.inputs });
        if span.end() > usize::from(channels) {
            let problem = Problem::Beyond { device: key.clone(), name };
            if !self.plan.problems.contains(&problem) {
                self.plan.problems.push(problem);
            }
            return None;
        }
        let endpoints = if output { &mut self.plan.outputs } else { &mut self.plan.inputs };
        let endpoint = match endpoints.iter().position(|e| e.device == *key) {
            Some(at) => at,
            None => {
                endpoints.push(Endpoint {
                    device: key.clone(),
                    name,
                    driver,
                    buffer_frames: setup.buffer_frames,
                    channels: usize::from(channels),
                });
                endpoints.len() - 1
            }
        };
        Some(Slot { endpoint, first: usize::from(span.first) })
    }

    /// Leaves the outputs to what the system plays on by default if the audience should hear a
    /// device and hears none.
    fn play_somewhere(&mut self) {
        let wiring = &mut self.plan.wiring;
        let heard = !wiring.master.is_empty() || wiring.decks.iter().any(|d| !d.direct.is_empty());
        let wanted = self.rig.cables.iter().find_map(|c| match (&c.from, &c.to) {
            (Source::Master | Source::Deck { .. }, Sink::Output { device, .. })
                if c.is_valid(self.plan.decks) =>
            {
                Some(device)
            }
            _ => None,
        });
        let Some(wanted) = wanted.filter(|_| !heard) else { return };
        *wiring = Wiring {
            decks: Default::default(),
            master: Vec::new(),
            headphones: Vec::new(),
            booth: Vec::new(),
            ..std::mem::take(wiring)
        };
        self.plan.outputs.clear();
        self.plan.missing = Some(self.name_of(self.rig.home().unwrap_or(wanted)));
    }
}

/// The plan of `rig` on the devices plugged in.
pub fn plan(rig: &Rig, devices: &[Device], ctx: Context) -> Plan {
    let mixes = |d: &&Device| d.controller.as_ref().is_some_and(|c| c.mixes_headphones);
    let mixing = devices.iter().filter(mixes).map(|d| d.key.clone()).collect();
    let mut builder = Builder { rig, devices, plan: Plan { decks: ctx.decks, mixing, ..Plan::default() } };
    let mut cables: Vec<_> = rig.cables.iter().collect();
    cables.sort_by_key(|c| rank(&c.from));
    for cable in cables {
        if !cable.is_valid(ctx.decks) {
            continue;
        }
        match (&cable.from, &cable.to) {
            (Source::Deck { deck }, Sink::Mixer { .. }) => {
                builder.plan.wiring.decks[usize::from(*deck)].mixer = true
            }
            (Source::Deck { deck }, Sink::Output { device, span }) => {
                if let Some(slot) = builder.slot(device, *span, true) {
                    builder.plan.wiring.decks[usize::from(*deck)].direct.push(slot);
                }
            }
            (from @ (Source::Master | Source::Headphones | Source::Booth), Sink::Output { device, span }) => {
                if let Some(slot) = builder.slot(device, *span, true) {
                    let wiring = &mut builder.plan.wiring;
                    match from {
                        Source::Master => wiring.master.push(slot),
                        Source::Headphones => wiring.headphones.push(slot),
                        _ => wiring.booth.push(slot),
                    }
                }
            }
            (Source::Input { device, span }, to) => {
                let Some(slot) = builder.slot(device, *span, false) else { continue };
                let wiring = &mut builder.plan.wiring;
                match to {
                    Sink::Deck { deck } => wiring.inputs[usize::from(*deck)] = Some(slot),
                    Sink::Mic => wiring.mic = Some((slot, span.stereo)),
                    Sink::Aux => wiring.aux = Some((slot, span.stereo)),
                    Sink::Record => wiring.record = Some(slot),
                    _ => {}
                }
            }
            (Source::Simulated, Sink::Deck { .. }) => builder.plan.simulated = true,
            _ => {}
        }
    }
    builder.play_somewhere();
    builder.plan
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device::testing::{card, controller, driver};
    use crate::ports::Cable;
    use prisme_audio_io::Backend;

    const TWO: Context = Context { decks: 2, mobile: false };

    fn planned(devices: &[Device]) -> Plan {
        let mut rig = Rig::default();
        rig.autowire(devices, TWO);
        plan(&rig, devices, TWO)
    }

    /// `plan` on devices opened with all the channels they have.
    fn resolved(plan: &Plan) -> Resolved {
        plan.resolve(&sides(&plan.outputs), &sides(&plan.inputs))
    }

    fn sides(endpoints: &[Endpoint]) -> Vec<Side> {
        let mut offset = 0;
        let mut side = |channels| {
            let side = Side { offset, channels };
            offset += channels;
            side
        };
        endpoints.iter().map(|e| side(e.channels)).collect()
    }

    fn out(device: &str, pair: u16) -> Sink {
        Sink::Output { device: DeviceKey::new(device), span: Span::pair(pair) }
    }

    fn input(device: &str, span: Span) -> Source {
        Source::Input { device: DeviceKey::new(device), span }
    }

    #[test]
    fn a_controller_and_its_card_play_the_master_on_one_two_and_the_headphones_on_three_four() {
        let plan = planned(&[controller("DDJ-FLX4", 4, true)]);
        assert_eq!(plan.outputs.len(), 1);
        assert!(plan.inputs.is_empty() && plan.problems.is_empty());
        let resolved = resolved(&plan);
        assert_eq!(resolved.routing, OutputRouting::default());
        assert_eq!(resolved.record, None);
    }

    #[test]
    fn a_controller_mixes_the_headphones_plugged_into_it_if_it_plays_the_master_too() {
        let mut flx4 = controller("DDJ-FLX4", 4, true);
        assert!(!planned(&[flx4.clone()]).headphones_mixed(), "one that does not");
        flx4.controller.as_mut().unwrap().mixes_headphones = true;
        assert!(planned(&[flx4.clone()]).headphones_mixed());
        let devices = [flx4, card("UMC404HD", 4, 4)];
        let wired = |edit: &dyn Fn(&mut Rig)| {
            let mut rig = Rig::default();
            rig.autowire(&devices, TWO);
            edit(&mut rig);
            plan(&rig, &devices, TWO).headphones_mixed()
        };
        assert!(wired(&|_| {}));
        assert!(!wired(&|rig| {
            rig.connect(Source::Master, out("UMC404HD", 0), 2).unwrap();
            rig.disconnect(&Source::Master, &out("DDJ-FLX4", 0));
        }));
        assert!(!wired(&|rig| rig.connect(Source::Headphones, out("UMC404HD", 1), 2).unwrap()));
        assert!(!wired(&|rig| rig.disconnect(&Source::Headphones, &out("DDJ-FLX4", 1))));
    }

    #[test]
    fn a_dj_interface_is_read_and_played_on_one_device() {
        let umc = card("UMC404HD", 4, 4);
        let mut rig = Rig::default();
        rig.autowire(std::slice::from_ref(&umc), TWO);
        let plan = plan(&rig, std::slice::from_ref(&umc), TWO);
        assert_eq!((plan.outputs.len(), plan.inputs.len()), (1, 1));
        let resolved = resolved(&plan);
        assert_eq!(resolved.deck_inputs, [Some(0), Some(2), None, None]);
        let external = OutputRouting::external([Some(0), Some(2), None, None], Pairs::NONE);
        assert_eq!(resolved.routing.decks[..2], external.decks[..2]);
        assert!(resolved.routing.master.is_empty() && resolved.routing.headphones.is_empty());
    }

    #[test]
    fn two_devices_are_two_endpoints_their_channels_one_after_the_other() {
        let flx4 = controller("DDJ-FLX4", 4, true);
        let umc = card("UMC404HD", 4, 4);
        let mut rig = Rig::default();
        rig.autowire(&[flx4.clone(), umc.clone()], TWO);
        rig.connect(Source::Deck { deck: 1 }, out("UMC404HD", 1), 2).unwrap();
        rig.disconnect(&Source::Deck { deck: 1 }, &Sink::Mixer { deck: 1 });
        rig.connect(input("UMC404HD", Span::pair(1)), Sink::Deck { deck: 1 }, 2).unwrap();
        let plan = plan(&rig, &[flx4, umc], TWO);
        assert_eq!(
            plan.outputs.iter().map(|e| e.device.as_str()).collect::<Vec<_>>(),
            ["DDJ-FLX4", "UMC404HD"]
        );
        assert_eq!(plan.inputs.iter().map(|e| e.device.as_str()).collect::<Vec<_>>(), ["UMC404HD"]);
        let resolved = resolved(&plan);
        assert!(resolved.routing.decks[0].mixer && !resolved.routing.decks[1].mixer);
        assert_eq!(
            resolved.routing.decks[1].direct.iter().collect::<Vec<_>>(),
            [4 + 2],
            "the UMC's pair 3-4 after the FLX4's four"
        );
        assert_eq!(resolved.deck_inputs[1], Some(2));
        let side = |offset, channels| Side { offset, channels };
        let opened = plan.resolve(&[side(0, 6), side(6, 4)], &[side(0, 4)]);
        assert_eq!(
            opened.routing.decks[1].direct.iter().collect::<Vec<_>>(),
            [8],
            "the FLX4 opened with six"
        );
        let opened = plan.resolve(&[side(0, 4), side(4, 2)], &[side(0, 2)]);
        assert!(opened.routing.decks[1].direct.is_empty(), "the UMC opened without its pair 3-4");
        assert_eq!(opened.deck_inputs[1], None);
    }

    #[test]
    fn a_cable_to_a_device_that_is_away_waits_and_says_so() {
        let flx4 = controller("DDJ-FLX4", 4, true);
        let umc = card("UMC404HD", 4, 4);
        let mut rig = Rig::default();
        rig.autowire(std::slice::from_ref(&umc), TWO);
        rig.autowire(std::slice::from_ref(&flx4), TWO);
        let plan = plan(&rig, std::slice::from_ref(&flx4), TWO);
        assert_eq!(
            plan.problems,
            [Problem::Absent { device: DeviceKey::new("UMC404HD"), name: "UMC404HD".into() }]
        );
        assert_eq!(plan.outputs.len(), 1, "the sound plays on the FLX4 meanwhile");
        assert_eq!(resolved(&plan).routing, OutputRouting::default());
    }

    #[test]
    fn channels_a_device_does_not_have_are_a_problem_and_nothing_plays_there() {
        let mut rig = Rig::default();
        let speakers = card("Speakers", 2, 0);
        rig.connect(Source::Master, out("Speakers", 0), 2).unwrap();
        rig.connect(Source::Headphones, out("Speakers", 1), 2).unwrap();
        let plan = plan(&rig, &[speakers], TWO);
        assert_eq!(
            plan.problems,
            [Problem::Beyond { device: DeviceKey::new("Speakers"), name: "Speakers".into() }]
        );
        assert_eq!(plan.wiring.master.len(), 1);
        assert!(plan.wiring.headphones.is_empty());
    }

    #[test]
    fn a_driver_the_dj_chose_is_the_one_opened_with_its_period() {
        let mut device = card("UMC404HD", 4, 4);
        device.drivers.push(driver(Backend::Asio, 10, 10));
        let mut rig = Rig::default();
        rig.set_driver(&device.key, Some(Backend::Asio));
        rig.set_buffer(&device.key, Some(128));
        rig.connect(Source::Master, out("UMC404HD", 4), 2).unwrap();
        let plan = plan(&rig, &[device], TWO);
        assert!(plan.problems.is_empty(), "pair 5-6 is there with ASIO's ten");
        assert_eq!(plan.outputs[0].driver.backend, Backend::Asio);
        assert_eq!((plan.outputs[0].channels, plan.outputs[0].buffer_frames), (10, Some(128)));
    }

    #[test]
    fn live_inputs_and_the_record_follow_their_cables() {
        let card = card("Interface", 4, 8);
        let mut rig = Rig::default();
        rig.connect(input("Interface", Span::mono(4)), Sink::Mic, 2).unwrap();
        rig.connect(input("Interface", Span::pair(3)), Sink::Aux, 2).unwrap();
        rig.connect(input("Interface", Span::pair(2)), Sink::Record, 2).unwrap();
        let plan = plan(&rig, &[card], TWO);
        assert!(!plan.simulated);
        let resolved = resolved(&plan);
        assert_eq!(resolved.mic, Some(InputChannels { first: 4, stereo: false }));
        assert_eq!(resolved.aux, Some(InputChannels { first: 6, stereo: true }));
        assert_eq!(resolved.record, Some(4));
        assert_eq!(resolved.deck_inputs, [None; MAX_DECKS]);
        let unopened = plan.resolve(&[], &[]);
        assert_eq!((unopened.mic, unopened.record), (None, None));
    }

    #[test]
    fn the_simulated_record_is_the_only_input_and_deck_a_reads_it() {
        let card = card("Interface", 4, 8);
        let mut rig = Rig::default();
        rig.connect(input("Interface", Span::mono(4)), Sink::Mic, 2).unwrap();
        rig.connect(input("Interface", Span::pair(2)), Sink::Record, 2).unwrap();
        rig.connect(Source::Simulated, Sink::Deck { deck: 0 }, 2).unwrap();
        let plan = plan(&rig, &[card], TWO);
        assert!(plan.simulated);
        let resolved = resolved(&plan);
        assert_eq!(resolved.deck_inputs, [Some(0), None, None, None], "deck A reads its signal");
        assert_eq!((resolved.mic, resolved.aux), (None, None), "no input is opened with it");
        assert_eq!(resolved.record, None);
    }

    #[test]
    fn the_endpoints_kept_are_renumbered_and_what_goes_to_the_others_waits() {
        let mut rig = Rig::default();
        rig.connect(Source::Master, out("A", 0), 2).unwrap();
        rig.connect(Source::Headphones, out("B", 0), 2).unwrap();
        rig.connect(Source::Deck { deck: 1 }, out("C", 1), 2).unwrap();
        rig.connect(input("A", Span::pair(0)), Sink::Deck { deck: 0 }, 2).unwrap();
        rig.connect(input("D", Span::pair(1)), Sink::Deck { deck: 1 }, 2).unwrap();
        rig.connect(input("D", Span::mono(0)), Sink::Mic, 2).unwrap();
        let devices = [card("A", 4, 4), card("B", 2, 0), card("C", 4, 0), card("D", 0, 4)];
        let whole = plan(&rig, &devices, TWO);
        assert_eq!(whole.outputs.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), ["A", "B", "C"]);
        let kept = whole.retaining(&[true, false, true], &[true, false]);
        assert_eq!(kept.outputs.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), ["A", "C"]);
        assert_eq!(kept.inputs.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), ["A"]);
        let resolved = resolved(&kept);
        assert_eq!(resolved.routing.master.iter().collect::<Vec<_>>(), [0]);
        assert!(resolved.routing.headphones.is_empty(), "B is not opened");
        assert_eq!(resolved.routing.decks[1].direct.iter().collect::<Vec<_>>(), [4 + 2], "C after A's four");
        assert_eq!(resolved.deck_inputs, [Some(0), None, None, None]);
        assert_eq!(resolved.mic, None);
        assert_eq!(
            kept.problems,
            [
                Problem::Unused { device: DeviceKey::new("B"), name: "B".into() },
                Problem::Unused { device: DeviceKey::new("D"), name: "D".into() },
            ]
        );
    }

    #[test]
    fn a_plan_that_does_not_open_leaves_the_devices_that_feed_the_decks_first() {
        let flx4 = controller("DDJ-FLX4", 4, true);
        let umc = card("UMC404HD", 4, 4);
        let devices = [flx4.clone(), umc.clone()];
        let mut rig = Rig::default();
        rig.autowire(&devices, TWO);
        rig.adopt(&umc, &devices, TWO);
        let names = |plan: &Plan| {
            let of = |e: &[Endpoint]| e.iter().map(|e| e.name.clone()).collect::<Vec<_>>();
            (of(&plan.outputs), of(&plan.inputs))
        };
        let fewer = plan(&rig, &devices, TWO).fewer();
        assert_eq!(fewer.len(), 2, "the controller has no inputs to leave after");
        assert_eq!(names(&fewer[0]), (vec!["DDJ-FLX4".into()], vec!["UMC404HD".into()]));
        assert_eq!(names(&fewer[1]), (vec!["DDJ-FLX4".into()], vec![]));
        assert_eq!(fewer[1].problems.len(), 1, "and says so");
        assert_eq!(plan(&rig, &devices, TWO).on_the_devices_of(&fewer[1]), fewer[1]);
        rig.connect(Source::Booth, out("UMC404HD", 0), 2).unwrap();
        let fewer = plan(&rig, &devices, TWO).fewer();
        assert_eq!(names(&fewer[1]), (vec!["DDJ-FLX4".into()], vec![]));
        assert_eq!(plan(&Rig::default(), &devices, TWO).fewer().len(), 1);
    }

    #[test]
    fn a_device_left_out_on_one_side_only_is_not_unused() {
        let mut rig = Rig::default();
        rig.connect(Source::Master, out("A", 0), 2).unwrap();
        rig.connect(input("A", Span::pair(0)), Sink::Deck { deck: 0 }, 2).unwrap();
        let kept = plan(&rig, &[card("A", 4, 4)], TWO).limited(1, 0);
        assert!(kept.problems.is_empty());
        assert_eq!(resolved(&kept).deck_inputs, [None; MAX_DECKS]);
    }

    #[test]
    fn the_sound_plays_on_the_systems_default_while_its_device_is_away() {
        let umc = card("UMC404HD", 4, 4);
        let mut rig = Rig::default();
        rig.autowire(std::slice::from_ref(&umc), TWO);
        rig.connect(Source::Headphones, out("Laptop", 0), 2).unwrap();
        let laptop = card("Laptop", 2, 0);
        let away = plan(&rig, std::slice::from_ref(&laptop), TWO);
        assert_eq!(away.missing.as_deref(), Some("UMC404HD"));
        assert!(away.outputs.is_empty(), "the headphones alone are no way to hear the decks");
        assert_eq!(resolved(&away).routing, OutputRouting::default());
        assert_eq!(plan(&rig, &[laptop, umc], TWO).missing, None);
        // nothing to hear by choice is not a device away
        let mut silent = Rig::default();
        silent.connect(Source::Deck { deck: 0 }, Sink::Mixer { deck: 0 }, 2).unwrap();
        assert_eq!(plan(&silent, &[], TWO).missing, None);
    }

    #[test]
    fn a_bus_is_played_on_each_pair_it_is_cabled_to_the_first_four() {
        let card = card("Big", 12, 0);
        let mut rig = Rig::default();
        for pair in 0..6 {
            rig.connect(Source::Master, out("Big", pair), 2).unwrap();
        }
        let plan = plan(&rig, &[card], TWO);
        assert_eq!(plan.wiring.master.len(), 6);
        assert_eq!(resolved(&plan).routing.master.iter().collect::<Vec<_>>(), [0, 2, 4, 6]);
    }

    #[test]
    fn cables_that_cannot_be_are_ignored() {
        let mut rig = Rig::default();
        rig.cables.push(Cable { from: Source::Master, to: Sink::Mic });
        rig.cables.push(Cable { from: Source::Deck { deck: 3 }, to: Sink::Mixer { deck: 3 } });
        let plan = plan(&rig, &[card("Speakers", 2, 0)], TWO);
        assert_eq!(plan, Plan { decks: 2, ..Plan::default() });
    }

    #[test]
    fn devices_beyond_those_that_can_be_opened_wait_and_say_so() {
        let flx4 = controller("DDJ-FLX4", 4, true);
        let umc = card("UMC404HD", 4, 4);
        let mut rig = Rig::default();
        rig.autowire(&[flx4.clone(), umc.clone()], TWO);
        rig.connect(Source::Deck { deck: 1 }, out("UMC404HD", 1), 2).unwrap();
        rig.connect(input("UMC404HD", Span::pair(0)), Sink::Deck { deck: 0 }, 2).unwrap();
        let full = plan(&rig, &[flx4.clone(), umc.clone()], TWO);
        assert_eq!((full.outputs.len(), full.inputs.len()), (2, 1));
        let one = full.clone().limited(1, 1);
        assert_eq!((one.outputs.len(), one.inputs.len()), (1, 1));
        assert_eq!(one.outputs[0].device.as_str(), "DDJ-FLX4");
        assert!(one.wiring.decks[1].direct.is_empty(), "deck B's direct pair was on the UMC");
        assert!(one.problems.is_empty(), "the UMC is still opened for its inputs");
        let none = full.limited(1, 0);
        assert!(none.inputs.is_empty() && none.wiring.inputs == [None; MAX_DECKS], "no input is opened");
        assert_eq!(
            none.problems,
            [Problem::Unused { device: DeviceKey::new("UMC404HD"), name: "UMC404HD".into() }],
            "the UMC is not opened at all"
        );
    }

    #[test]
    fn no_device_to_play_on_leaves_the_software_mixer_on_the_default_devices() {
        let plan = Plan { decks: 2, ..Plan::default() };
        assert_eq!(resolved(&plan).routing, OutputRouting::default());
    }

    #[test]
    fn plans_that_open_the_same_devices_differ_by_their_cables_only() {
        let umc = card("UMC404HD", 4, 4);
        let mut rig = Rig::default();
        rig.autowire(std::slice::from_ref(&umc), TWO);
        let before = plan(&rig, std::slice::from_ref(&umc), TWO);
        rig.set_style(crate::Style::Software, std::slice::from_ref(&umc), TWO);
        let after = plan(&rig, std::slice::from_ref(&umc), TWO);
        assert!(before.same_devices(&after) && before != after);
        rig.set_driver(&umc.key, Some(Backend::Wasapi));
        rig.set_buffer(&umc.key, Some(64));
        assert!(!before.same_devices(&plan(&rig, std::slice::from_ref(&umc), TWO)), "another period");
    }
}

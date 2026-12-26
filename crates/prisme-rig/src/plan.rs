//! The rig as the audio needs it: the devices to open, and where each thing plays and comes in.

use crate::device::{Access, Device, DeviceKey, Handle, Side};
use crate::ports::{Sink, Source, Span};
use crate::rig::Rig;
use prisme_audio_io::{Backend, Side as Opened};
use prisme_engine::{ChannelSet, Channels, DeckRoute, OutputRouting, Through, Throughs, MAX_DECKS};
use serde::Serialize;

/// What is opened of a device, to play on it or to listen to it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Endpoint {
    pub device: DeviceKey,
    pub name: String,
    pub backend: Backend,
    /// None for what the system plays on, or listens to, by default.
    pub handle: Option<Handle>,
    /// The period asked of it, in frames.
    pub buffer_frames: Option<u32>,
    pub channels: usize,
}

impl Endpoint {
    /// Whether `other` is the same one, however it is opened.
    fn is(&self, other: &Self) -> bool {
        self.device == other.device && self.handle == other.handle
    }
}

/// Channels on an endpoint: where, among the endpoints of a side, the first one, and whether it is
/// that of a pair.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Slot {
    pub endpoint: usize,
    pub first: usize,
    pub stereo: bool,
}

impl Slot {
    /// Its channels among those of `sides`, if its device was opened with them.
    fn among(self, sides: &[Opened]) -> Option<Channels> {
        let side = sides.get(self.endpoint)?;
        let there = self.first + usize::from(self.stereo) < side.channels;
        Channels::new(side.offset + self.first, self.stereo).filter(|_| there)
    }
}

/// What each thing plays on and comes in by, as slots of the endpoints.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Wiring {
    /// Each deck alone, before the mixer.
    pub decks: [Vec<Slot>; MAX_DECKS],
    pub master: Vec<Slot>,
    pub headphones: Vec<Slot>,
    pub booth: Vec<Slot>,
    /// What comes into each deck.
    pub inputs: [Vec<Slot>; MAX_DECKS],
    pub mic: Vec<Slot>,
    pub aux: Vec<Slot>,
    /// The inputs recorded in place of the master.
    pub record: Vec<Slot>,
    /// The inputs heard as they come, and where.
    pub through: Vec<(Slot, Slot)>,
}

/// What is wrong with a cable.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(rename = "RigProblem"))]
pub enum Problem {
    /// Its device is not plugged in.
    Absent { device: DeviceKey, name: String },
    /// It goes to channels the device does not have, with the driver it is opened with.
    Beyond { device: DeviceKey, name: String },
    /// Its device does not open beside the others.
    Unused { device: DeviceKey, name: String },
    /// Its device opens on the other side alone.
    Shut { device: DeviceKey, name: String, side: Side },
    /// Its controller is held by another program.
    Held { device: DeviceKey, name: String },
    /// Its controller is turned off.
    Off { device: DeviceKey, name: String },
}

impl Problem {
    pub fn device(&self) -> &DeviceKey {
        match self {
            Problem::Absent { device, .. }
            | Problem::Beyond { device, .. }
            | Problem::Unused { device, .. }
            | Problem::Shut { device, .. }
            | Problem::Held { device, .. }
            | Problem::Off { device, .. } => device,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Plan {
    /// The devices to play on, the one the master is on first; none, and what the system plays on
    /// by default keeps the time, silent.
    pub outputs: Vec<Endpoint>,
    /// The devices to come in by.
    pub inputs: Vec<Endpoint>,
    pub wiring: Wiring,
    /// The decks are mixed by the DJ's own mixer (see [`Rig::mixed_outside`]).
    pub mixed_outside: bool,
    /// Something drives Prisme's mixer (see [`Rig::mixer_driven`]).
    pub mixer_driven: bool,
    /// The record that drives deck A is the one Prisme plays itself.
    pub simulated: bool,
    pub problems: Vec<Problem>,
    /// The device the audience should hear, while none of those it could is there.
    pub missing: Option<String>,
    /// How many decks there are.
    pub decks: usize,
}

/// The routing and the inputs as the engine takes them, the channels of the devices put one after
/// the other.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Resolved {
    pub routing: OutputRouting,
    pub through: Throughs,
    pub deck_inputs: [ChannelSet; MAX_DECKS],
    pub mic: ChannelSet,
    pub aux: ChannelSet,
    /// The inputs recorded in place of the master.
    pub record: ChannelSet,
}

impl Plan {
    /// Whether `other` opens the same devices, the same way: nothing but the cables between the
    /// ports differs, which the engine takes while it runs.
    pub fn same_devices(&self, other: &Self) -> bool {
        self.outputs == other.outputs && self.inputs == other.inputs && self.simulated == other.simulated
    }

    /// The plan, then what is left of it for an audio that could not open all its devices: without
    /// those that only come in, then with nothing that comes in, then on the first one alone, both
    /// ways then only to play.
    pub fn fewer(&self) -> Vec<Self> {
        let plays_on = |e: &Endpoint| self.outputs.iter().any(|o| o.device == e.device);
        let first = |e: &Endpoint| self.outputs.first().is_some_and(|o| o.device == e.device);
        let every = vec![true; self.outputs.len()];
        let alone: Vec<bool> = self.outputs.iter().map(first).collect();
        let inputs = |keep: &dyn Fn(&Endpoint) -> bool| self.inputs.iter().map(keep).collect::<Vec<_>>();
        let left = [
            (&every, inputs(&plays_on)),
            (&every, Vec::new()),
            (&alone, inputs(&first)),
            (&alone, Vec::new()),
        ];
        let mut plans = vec![self.clone()];
        for (outputs, inputs) in left {
            let plan = self.clone().retaining(outputs, &inputs);
            if !plans.iter().any(|p| p.same_devices(&plan)) {
                plans.push(plan);
            }
        }
        plans
    }

    /// The plan for an audio that opens only the devices `opened` has, each on the same side.
    pub fn on_the_devices_of(self, opened: &Self) -> Self {
        let kept = |mine: &[Endpoint], theirs: &[Endpoint]| {
            mine.iter().map(|e| theirs.iter().any(|o| o.is(e))).collect::<Vec<_>>()
        };
        let (outputs, inputs) = (kept(&self.outputs, &opened.outputs), kept(&self.inputs, &opened.inputs));
        self.retaining(&outputs, &inputs)
    }

    /// The plan for an audio that opens only the endpoints `outputs` and `inputs` keep (one flag
    /// each, in order, those after the last left out): the others are not opened, what is cabled to
    /// them waits, and they are told of.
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
        let dropped_outputs = dropped_outputs.into_iter().map(|e| (e, Side::Outputs));
        let dropped_inputs = dropped_inputs.into_iter().map(|e| (e, Side::Inputs));
        for (Endpoint { device, name, .. }, side) in dropped_outputs.chain(dropped_inputs) {
            let used = kept_outputs.iter().chain(&kept_inputs).any(|e| e.device == device);
            let problem = if used {
                Problem::Shut { device, name, side }
            } else {
                let shut = |p: &Problem| matches!(p, Problem::Shut { .. }) && *p.device() == device;
                self.problems.retain(|p| !shut(p));
                Problem::Unused { device, name }
            };
            if !self.problems.contains(&problem) {
                self.problems.push(problem);
            }
        }
        self.outputs = kept_outputs;
        self.inputs = kept_inputs;
        let slot = |to: &[Option<usize>], slot: Slot| {
            to.get(slot.endpoint).copied().flatten().map(|endpoint| Slot { endpoint, ..slot })
        };
        let wiring = &mut self.wiring;
        let buses = [&mut wiring.master, &mut wiring.headphones, &mut wiring.booth];
        for slots in wiring.decks.iter_mut().chain(buses) {
            *slots = slots.iter().filter_map(|s| slot(&out_to, *s)).collect();
        }
        for slots in wiring.inputs.iter_mut().chain([&mut wiring.mic, &mut wiring.aux, &mut wiring.record]) {
            *slots = slots.iter().filter_map(|s| slot(&in_to, *s)).collect();
        }
        let through = wiring.through.iter();
        wiring.through = through.filter_map(|(i, o)| Some((slot(&in_to, *i)?, slot(&out_to, *o)?))).collect();
        self
    }

    /// The wiring on the channels of the devices as they were opened, `outputs` and `inputs` being
    /// where those of each fall among all: what goes to a device that was not opened, or to
    /// channels it was opened without, is left out.
    pub fn resolve(&self, outputs: &[Opened], inputs: &[Opened]) -> Resolved {
        let set = |slots: &[Slot], sides| ChannelSet::of(slots.iter().filter_map(|s| s.among(sides)));
        let wiring = &self.wiring;
        let through =
            |(from, to): &(Slot, Slot)| Some(Through { from: from.among(inputs)?, to: to.among(outputs)? });
        let deck = |d: usize| DeckRoute {
            mixer: !self.mixed_outside,
            direct: set(&wiring.decks[d], outputs),
            channel: !self.mixed_outside || self.mixer_driven,
        };
        let routing = OutputRouting {
            decks: std::array::from_fn(deck),
            master: set(&wiring.master, outputs),
            headphones: set(&wiring.headphones, outputs),
            booth: set(&wiring.booth, outputs),
        };
        if self.simulated {
            // the engine's input is the simulated record alone
            return Resolved {
                routing,
                through: Throughs::NONE,
                deck_inputs: std::array::from_fn(|d| ChannelSet::pairs((d == 0).then_some(0))),
                mic: ChannelSet::NONE,
                aux: ChannelSet::NONE,
                record: ChannelSet::NONE,
            };
        }
        Resolved {
            routing,
            through: Throughs::of(wiring.through.iter().filter_map(through)),
            deck_inputs: std::array::from_fn(|d| set(&wiring.inputs[d], inputs)),
            mic: set(&wiring.mic, inputs),
            aux: set(&wiring.aux, inputs),
            record: set(&wiring.record, inputs),
        }
    }
}

/// How the sources come, so that the master's device is the first one opened.
fn rank(source: &Source) -> u8 {
    match source {
        Source::Master => 0,
        Source::Deck { .. } => 1,
        Source::Headphones => 2,
        Source::Booth => 3,
        Source::Input { .. } | Source::Simulated | Source::Control { .. } => 4,
    }
}

struct Builder<'a> {
    rig: &'a Rig,
    devices: &'a [Device],
    plan: Plan,
}

impl Builder<'_> {
    fn tell(&mut self, problem: Problem) {
        if !self.plan.problems.contains(&problem) {
            self.plan.problems.push(problem);
        }
    }

    /// What `key` was called while it was there.
    fn name_of(&self, key: &DeviceKey) -> String {
        let known = |k: &&crate::Known| k.key == *key || k.controller.as_ref().is_some_and(|c| c.key == *key);
        let known = self.rig.known.iter().find(known);
        known.map_or_else(|| key.to_string(), |k| k.away().title().to_owned())
    }

    /// The channels `span` of `key` as a slot of the outputs or the inputs.
    fn slot(&mut self, key: &DeviceKey, span: Span, side: Side) -> Option<Slot> {
        let setup = self.rig.setup_of(key);
        let device = self.devices.iter().find(|d| d.key == *key);
        let Some((device, driver)) = device.and_then(|d| Some((d, d.driver(setup.driver)?))) else {
            self.tell(Problem::Absent { device: key.clone(), name: self.name_of(key) });
            return None;
        };
        let name = device.title().to_owned();
        let Some((stream, first)) = driver.stream_at(side, span) else {
            self.tell(Problem::Beyond { device: key.clone(), name });
            return None;
        };
        let endpoint = Endpoint {
            device: key.clone(),
            name,
            backend: driver.backend,
            handle: stream.handle.clone(),
            buffer_frames: setup.buffer_frames,
            channels: usize::from(stream.channels),
        };
        let endpoints = match side {
            Side::Outputs => &mut self.plan.outputs,
            Side::Inputs => &mut self.plan.inputs,
        };
        let at = endpoints.iter().position(|e| *e == endpoint).unwrap_or_else(|| {
            endpoints.push(endpoint);
            endpoints.len() - 1
        });
        Some(Slot { endpoint: at, first, stereo: span.stereo })
    }

    /// Tells of `controller` if what it sends does not reach Prisme.
    fn look_for(&mut self, controller: &DeviceKey) {
        let mut controllers = self.devices.iter().filter_map(|d| d.controller.as_ref());
        let there = controllers.find(|c| c.key == *controller && c.port.is_some());
        let device = controller.clone();
        let Some(there) = there else {
            return self.tell(Problem::Absent { device, name: self.name_of(controller) });
        };
        let name = there.model.clone();
        match there.access {
            Access::Held => self.tell(Problem::Held { device, name }),
            Access::Off => self.tell(Problem::Off { device, name }),
            Access::Open | Access::Unopened => {}
        }
    }

    /// The name of the device the audience should hear, if none of those it could is there.
    fn missing(&self) -> Option<String> {
        let wiring = &self.plan.wiring;
        if !wiring.master.is_empty() || wiring.decks.iter().any(|deck| !deck.is_empty()) {
            return None;
        }
        let heard = |from: &Source| matches!(from, Source::Master | Source::Deck { .. });
        let mut cables = self.rig.cables.iter().filter(|c| heard(&c.from) && c.is_valid(self.plan.decks));
        cables.find_map(|c| c.devices().next()).map(|device| self.name_of(device))
    }
}

/// The plan of `rig` on the devices plugged in, with `decks` decks. The devices cabled to the other
/// decks are opened too, after the rest: the decks come and go with the audio running.
pub fn plan(rig: &Rig, devices: &[Device], decks: usize) -> Plan {
    let (mixed_outside, mixer_driven) = (rig.mixed_outside(decks), rig.mixer_driven(decks));
    let plan = Plan { decks, mixed_outside, mixer_driven, ..Plan::default() };
    let mut builder = Builder { rig, devices, plan };
    let possible = rig.cables.iter().filter(|c| c.is_valid(MAX_DECKS));
    let (mut cables, spare): (Vec<_>, Vec<_>) = possible.partition(|c| c.is_valid(decks));
    cables.sort_by_key(|c| rank(&c.from));
    for cable in cables {
        match (&cable.from, &cable.to) {
            (Source::Input { device: from, span }, Sink::Output { device: to, span: out }) => {
                let input = builder.slot(from, *span, Side::Inputs);
                let output = builder.slot(to, *out, Side::Outputs);
                builder.plan.wiring.through.extend(input.zip(output));
            }
            (from, Sink::Output { device, span }) => {
                let Some(slot) = builder.slot(device, *span, Side::Outputs) else { continue };
                let wiring = &mut builder.plan.wiring;
                match from {
                    Source::Deck { deck } => wiring.decks[usize::from(*deck)].push(slot),
                    Source::Master => wiring.master.push(slot),
                    Source::Headphones => wiring.headphones.push(slot),
                    _ => wiring.booth.push(slot),
                }
            }
            (Source::Input { device, span }, to) => {
                let Some(slot) = builder.slot(device, *span, Side::Inputs) else { continue };
                let wiring = &mut builder.plan.wiring;
                match to {
                    Sink::Deck { deck } => wiring.inputs[usize::from(*deck)].push(slot),
                    Sink::Mic => wiring.mic.push(slot),
                    Sink::Aux => wiring.aux.push(slot),
                    _ => wiring.record.push(slot),
                }
            }
            (Source::Simulated, _) => builder.plan.simulated = true,
            (Source::Control { controller, .. }, _) => builder.look_for(controller),
            _ => {}
        }
    }
    let told = builder.plan.problems.len();
    for cable in spare {
        if let Source::Input { device, span } = &cable.from {
            builder.slot(device, *span, Side::Inputs);
        }
        if let Sink::Output { device, span } = &cable.to {
            builder.slot(device, *span, Side::Outputs);
        }
    }
    // what these wait for is told with their decks
    builder.plan.problems.truncate(told);
    builder.plan.missing = builder.missing();
    builder.plan
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device::testing::{card, controller, driver, stream};
    use crate::ports::{Cable, ControlPart};

    fn rig(cables: impl IntoIterator<Item = (Source, Sink)>) -> Rig {
        let mut rig = Rig::default();
        for (from, to) in cables {
            rig.connect(from, to, MAX_DECKS).unwrap();
        }
        rig
    }

    /// `plan` on devices opened with all the channels they have.
    fn resolved(plan: &Plan) -> Resolved {
        plan.resolve(&sides(&plan.outputs), &sides(&plan.inputs))
    }

    fn sides(endpoints: &[Endpoint]) -> Vec<Opened> {
        let mut offset = 0;
        let mut side = |channels| {
            let side = Opened { offset, channels };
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

    /// The first channel of each pair of `set`.
    fn pairs(set: ChannelSet) -> Vec<usize> {
        set.iter().map(|c| usize::from(c.first)).collect()
    }

    fn names(endpoints: &[Endpoint]) -> Vec<&str> {
        endpoints.iter().map(|e| e.name.as_str()).collect()
    }

    fn absent(device: &str) -> Problem {
        Problem::Absent { device: DeviceKey::new(device), name: device.into() }
    }

    #[test]
    fn nothing_cabled_plays_nowhere() {
        let plan = plan(&Rig::default(), &[controller("DDJ-FLX4", 4), card("UMC", 4, 4)], 2);
        assert_eq!(plan, Plan { decks: 2, ..Plan::default() });
        let routing = resolved(&plan).routing;
        assert_eq!(routing, OutputRouting::software(ChannelSet::NONE, ChannelSet::NONE, ChannelSet::NONE));
    }

    #[test]
    fn the_buses_play_where_they_are_cabled() {
        let rig = rig([
            (Source::Headphones, out("Computer", 0)),
            (Source::Headphones, out("DDJ-FLX4", 1)),
            (Source::Master, out("DDJ-FLX4", 0)),
        ]);
        let plan = plan(&rig, &[controller("DDJ-FLX4", 4), card("Computer", 2, 0)], 2);
        assert_eq!(names(&plan.outputs), ["DDJ-FLX4", "Computer"], "the master's first");
        assert!(plan.inputs.is_empty() && plan.problems.is_empty() && plan.missing.is_none());
        let routing = resolved(&plan).routing;
        assert!(routing.decks.iter().all(|d| d.mixer && d.direct.is_empty()));
        assert_eq!((pairs(routing.master), pairs(routing.headphones)), (vec![0], vec![4, 2]));
    }

    #[test]
    fn a_link_added_or_cut_changes_nothing_for_the_others() {
        let devices = [controller("DDJ-FLX4", 4), card("Computer", 2, 0)];
        let mut rig = rig([(Source::Master, out("DDJ-FLX4", 0)), (Source::Headphones, out("DDJ-FLX4", 1))]);
        let before = plan(&rig, &devices, 2);
        rig.connect(Source::Headphones, out("Computer", 0), 2).unwrap();
        let both = resolved(&plan(&rig, &devices, 2)).routing;
        assert_eq!((pairs(both.master), pairs(both.headphones)), (vec![0], vec![2, 4]));
        rig.disconnect(&Source::Headphones, &out("Computer", 0));
        assert_eq!(plan(&rig, &devices, 2), before);
    }

    #[test]
    fn decks_on_outputs_of_their_own_are_mixed_by_the_mixer_of_the_dj() {
        let umc = card("UMC404HD", 4, 4);
        let decks =
            [(Source::Deck { deck: 0 }, out("UMC404HD", 0)), (Source::Deck { deck: 1 }, out("UMC404HD", 1))];
        let records = [
            (input("UMC404HD", Span::pair(0)), Sink::Deck { deck: 0 }),
            (input("UMC404HD", Span::pair(1)), Sink::Deck { deck: 1 }),
        ];
        let mut rig = rig(decks.into_iter().chain(records));
        let outside = plan(&rig, std::slice::from_ref(&umc), 2);
        assert_eq!((outside.outputs.len(), outside.inputs.len()), (1, 1));
        let found = resolved(&outside);
        assert_eq!(found.deck_inputs.map(pairs), [vec![0], vec![2], vec![], vec![]]);
        assert!(!found.routing.any_mixed() && found.routing.master.is_empty());
        assert_eq!(
            (pairs(found.routing.decks[0].direct), pairs(found.routing.decks[1].direct)),
            (vec![0], vec![2])
        );
        rig.connect(Source::Master, out("UMC404HD", 0), 2).unwrap();
        let both = resolved(&plan(&rig, &[umc], 2)).routing;
        assert!(both.any_mixed() && pairs(both.master) == [0]);
        assert_eq!(pairs(both.decks[1].direct), [2], "and still on its own outputs");
    }

    #[test]
    fn two_devices_are_two_endpoints_their_channels_one_after_the_other() {
        let rig = rig([
            (Source::Master, out("DDJ-FLX4", 0)),
            (Source::Deck { deck: 1 }, out("UMC404HD", 1)),
            (input("UMC404HD", Span::pair(1)), Sink::Deck { deck: 1 }),
        ]);
        let plan = plan(&rig, &[controller("DDJ-FLX4", 4), card("UMC404HD", 4, 4)], 2);
        assert_eq!(names(&plan.outputs), ["DDJ-FLX4", "UMC404HD"]);
        assert_eq!(names(&plan.inputs), ["UMC404HD"]);
        let found = resolved(&plan);
        assert_eq!(pairs(found.routing.decks[1].direct), [4 + 2], "the UMC's pair 3-4 after the FLX4's four");
        assert_eq!(pairs(found.deck_inputs[1]), [2]);
        let side = |offset, channels| Opened { offset, channels };
        let opened = plan.resolve(&[side(0, 6), side(6, 4)], &[side(0, 4)]);
        assert_eq!(pairs(opened.routing.decks[1].direct), [8], "the FLX4 opened with six");
        let opened = plan.resolve(&[side(0, 4), side(4, 2)], &[side(0, 2)]);
        assert!(opened.routing.decks[1].direct.is_empty(), "the UMC opened without its pair 3-4");
        assert!(opened.deck_inputs[1].is_empty());
    }

    #[test]
    fn each_stream_of_a_card_is_opened_if_a_cable_needs_it() {
        let mut scarlett = card("Scarlett", 0, 0);
        scarlett.drivers[0].outputs = vec![stream("OUT 1-2", 2), stream("OUT 3-4", 2), stream("OUT 5-6", 2)];
        let rig = rig([(Source::Master, out("Scarlett", 0)), (Source::Headphones, out("Scarlett", 2))]);
        let plan = plan(&rig, &[scarlett], 2);
        let opened: Vec<_> = plan.outputs.iter().map(|e| e.handle.as_ref().unwrap().id.as_str()).collect();
        assert_eq!(opened, ["OUT 1-2", "OUT 5-6"]);
        let routing = resolved(&plan).routing;
        assert_eq!((pairs(routing.master), pairs(routing.headphones)), (vec![0], vec![2]));
    }

    #[test]
    fn a_cable_to_a_device_that_is_away_waits_and_says_so() {
        let mut rig = rig([
            (Source::Master, out("UMC404HD", 0)),
            (Source::Headphones, out("Laptop", 0)),
            (
                Source::Control { controller: DeviceKey::new("DDJ-FLX4"), part: ControlPart::Mixer },
                Sink::Mixer,
            ),
        ]);
        rig.observe(&[card("UMC404HD", 4, 4), controller("DDJ-FLX4", 4)]);
        let away = plan(&rig, &[card("Laptop", 2, 0)], 2);
        assert_eq!(away.problems, [absent("UMC404HD"), absent("DDJ-FLX4")]);
        assert_eq!(away.missing.as_deref(), Some("UMC404HD"), "the audience hears nothing");
        let routing = resolved(&away).routing;
        assert!(routing.master.is_empty(), "nothing plays where nobody asked for it");
        assert_eq!(pairs(routing.headphones), [0]);
        let there = plan(&rig, &[card("UMC404HD", 4, 4), card("Laptop", 2, 0), controller("DDJ-FLX4", 4)], 2);
        assert!(there.problems.is_empty() && there.missing.is_none());
    }

    #[test]
    fn a_controller_that_does_not_reach_prisme_is_told_with_the_reason() {
        let rig = rig([(
            Source::Control { controller: DeviceKey::new("DDJ-FLX4"), part: ControlPart::Mixer },
            Sink::Mixer,
        )]);
        let problems = |access: Access, port: Option<&str>| {
            let mut flx4 = controller("DDJ-FLX4", 4);
            let its = flx4.controller.as_mut().unwrap();
            (its.access, its.port) = (access, port.map(str::to_owned));
            plan(&rig, &[flx4], 2).problems
        };
        let (device, name) = (DeviceKey::new("DDJ-FLX4"), "DDJ-FLX4".to_owned());
        assert_eq!(problems(Access::Open, Some("DDJ-FLX4")), []);
        assert_eq!(problems(Access::Unopened, Some("DDJ-FLX4")), [], "it is about to open");
        assert_eq!(problems(Access::Unopened, None), [absent("DDJ-FLX4")], "its card alone is there");
        let held = Problem::Held { device: device.clone(), name: name.clone() };
        assert_eq!(problems(Access::Held, Some("DDJ-FLX4")), [held]);
        assert_eq!(problems(Access::Off, Some("DDJ-FLX4")), [Problem::Off { device, name }]);
    }

    #[test]
    fn channels_a_device_does_not_have_are_a_problem_and_nothing_plays_there() {
        let rig = rig([(Source::Master, out("Speakers", 0)), (Source::Headphones, out("Speakers", 1))]);
        let plan = plan(&rig, &[card("Speakers", 2, 0)], 2);
        let beyond = Problem::Beyond { device: DeviceKey::new("Speakers"), name: "Speakers".into() };
        assert_eq!(plan.problems, [beyond]);
        assert_eq!((plan.wiring.master.len(), plan.wiring.headphones.len()), (1, 0));
    }

    #[test]
    fn a_driver_the_dj_chose_is_the_one_opened_with_its_period() {
        let mut device = card("UMC404HD", 4, 4);
        device.drivers.push(driver(Backend::Asio, 10, 10));
        let mut rig = rig([(Source::Master, out("UMC404HD", 4))]);
        rig.set_driver(&device.key, Some(Backend::Asio));
        rig.set_buffer(&device.key, Some(128));
        let plan = plan(&rig, &[device], 2);
        assert!(plan.problems.is_empty(), "pair 9-10 is there with ASIO's ten");
        let [opened] = &plan.outputs[..] else { panic!("one device") };
        assert_eq!((opened.backend, opened.channels, opened.buffer_frames), (Backend::Asio, 10, Some(128)));
    }

    #[test]
    fn live_inputs_and_the_record_follow_their_cables() {
        let rig = rig([
            (input("Interface", Span::mono(4)), Sink::Mic),
            (input("Interface", Span::pair(3)), Sink::Aux),
            (input("Interface", Span::pair(2)), Sink::Record),
        ]);
        let plan = plan(&rig, &[card("Interface", 4, 8)], 2);
        let found = resolved(&plan);
        assert_eq!(found.mic, ChannelSet::of([Channels { first: 4, stereo: false }]));
        assert_eq!(found.aux, ChannelSet::pair(6));
        assert_eq!((found.record, found.deck_inputs), (ChannelSet::pair(4), [ChannelSet::NONE; MAX_DECKS]));
        let unopened = plan.resolve(&[], &[]);
        assert!(unopened.mic.is_empty() && unopened.record.is_empty());
    }

    #[test]
    fn several_inputs_go_to_one_place_and_one_goes_straight_out() {
        let rig = rig([
            (input("Interface", Span::mono(0)), Sink::Mic),
            (input("USB microphone", Span::mono(0)), Sink::Mic),
            (input("Interface", Span::pair(1)), Sink::Deck { deck: 0 }),
            (input("Interface", Span::pair(2)), Sink::Deck { deck: 0 }),
            (input("Interface", Span::pair(1)), out("Speakers", 0)),
        ]);
        let devices = [card("Interface", 0, 6), card("USB microphone", 0, 1), card("Speakers", 2, 0)];
        let plan = plan(&rig, &devices, 2);
        assert!(plan.problems.is_empty(), "{:?}", plan.problems);
        let found = resolved(&plan);
        assert_eq!((pairs(found.mic), pairs(found.deck_inputs[0])), (vec![0, 6], vec![2, 4]));
        let pair = |first| Channels { first, stereo: true };
        assert_eq!(found.through, Throughs::of([Through { from: pair(2), to: pair(0) }]));
        let shut = plan.clone().retaining(&[true], &[]);
        assert_eq!(resolved(&shut).through, Throughs::NONE, "its input is not opened");
    }

    #[test]
    fn the_simulated_record_is_the_only_input_and_deck_a_reads_it() {
        let rig = rig([
            (input("Interface", Span::mono(4)), Sink::Mic),
            (input("Interface", Span::pair(2)), Sink::Record),
            (Source::Simulated, Sink::Deck { deck: 0 }),
        ]);
        let plan = plan(&rig, &[card("Interface", 4, 8)], 2);
        assert!(plan.simulated);
        let found = resolved(&plan);
        assert_eq!(
            found.deck_inputs.map(pairs),
            [vec![0], vec![], vec![], vec![]],
            "deck A reads its signal"
        );
        let live = [found.mic, found.aux, found.record];
        assert_eq!(live, [ChannelSet::NONE; 3], "no input is opened with it");
    }

    #[test]
    fn the_endpoints_kept_are_renumbered_and_what_goes_to_the_others_waits() {
        let rig = rig([
            (Source::Master, out("A", 0)),
            (Source::Deck { deck: 1 }, out("C", 1)),
            (Source::Headphones, out("B", 0)),
            (input("A", Span::pair(0)), Sink::Deck { deck: 0 }),
            (input("D", Span::pair(1)), Sink::Deck { deck: 1 }),
            (input("D", Span::mono(0)), Sink::Mic),
        ]);
        let devices = [card("A", 4, 4), card("B", 2, 0), card("C", 4, 0), card("D", 0, 4)];
        let whole = plan(&rig, &devices, 2);
        assert_eq!(names(&whole.outputs), ["A", "C", "B"]);
        let kept = whole.retaining(&[true, true, false], &[true, false]);
        assert_eq!((names(&kept.outputs), names(&kept.inputs)), (vec!["A", "C"], vec!["A"]));
        let found = resolved(&kept);
        assert_eq!(pairs(found.routing.master), [0]);
        assert!(found.routing.headphones.is_empty(), "B is not opened");
        assert_eq!(pairs(found.routing.decks[1].direct), [4 + 2], "C after A's four");
        assert_eq!(found.deck_inputs.map(pairs), [vec![0], vec![], vec![], vec![]]);
        assert!(found.mic.is_empty());
        let unused = |device: &str| Problem::Unused { device: DeviceKey::new(device), name: device.into() };
        assert_eq!(kept.problems, [unused("B"), unused("D")]);
    }

    #[test]
    fn a_plan_that_does_not_open_leaves_the_devices_that_feed_the_decks_first() {
        let devices = [controller("DDJ-FLX4", 4), card("UMC404HD", 4, 4)];
        let mut rig = rig([
            (Source::Master, out("DDJ-FLX4", 0)),
            (input("UMC404HD", Span::pair(0)), Sink::Deck { deck: 0 }),
        ]);
        let whole = plan(&rig, &devices, 2);
        let fewer = whole.fewer();
        assert_eq!(fewer.len(), 2, "the controller has no inputs to leave after");
        assert_eq!(names(&fewer[0].inputs), ["UMC404HD"]);
        assert_eq!((names(&fewer[1].outputs), names(&fewer[1].inputs)), (vec!["DDJ-FLX4"], vec![]));
        assert_eq!(fewer[1].problems.len(), 1, "and says so");
        assert_eq!(whole.on_the_devices_of(&fewer[1]), fewer[1]);
        rig.connect(Source::Booth, out("UMC404HD", 0), 2).unwrap();
        let fewer = plan(&rig, &devices, 2).fewer();
        assert_eq!(names(&fewer[1].outputs), ["DDJ-FLX4", "UMC404HD"], "an input that is refused");
        assert_eq!((names(&fewer[2].outputs), fewer.len()), (vec!["DDJ-FLX4"], 3));
        assert!(fewer[1..].iter().all(|p| p.inputs.is_empty()));
        assert_eq!(plan(&Rig::default(), &devices, 2).fewer().len(), 1);
    }

    #[test]
    fn a_device_left_out_on_one_side_says_which_then_that_it_is_not_used() {
        let rig = rig([(Source::Master, out("A", 0)), (input("A", Span::pair(0)), Sink::Deck { deck: 0 })]);
        let kept = plan(&rig, &[card("A", 4, 4)], 2).retaining(&[true], &[]);
        let (device, name) = (DeviceKey::new("A"), "A".to_owned());
        let shut = Problem::Shut { device: device.clone(), name: name.clone(), side: Side::Inputs };
        assert_eq!(kept.problems, [shut]);
        assert_eq!(resolved(&kept).deck_inputs, [ChannelSet::NONE; MAX_DECKS]);
        assert_eq!(kept.retaining(&[], &[]).problems, [Problem::Unused { device, name }]);
    }

    #[test]
    fn cables_that_cannot_be_are_ignored() {
        let mut rig = Rig::default();
        rig.cables.push(Cable { from: Source::Master, to: Sink::Mic });
        rig.cables.push(Cable { from: Source::Deck { deck: 7 }, to: out("Speakers", 0) });
        assert_eq!(plan(&rig, &[card("Speakers", 2, 0)], 2), Plan { decks: 2, ..Plan::default() });
    }

    #[test]
    fn two_decks_or_four_open_the_same_devices() {
        let devices = [card("UMC", 4, 4), card("Xone", 2, 2)];
        let rig = rig([
            (input("Xone", Span::pair(0)), Sink::Deck { deck: 2 }),
            (Source::Deck { deck: 3 }, out("Away", 0)),
            (Source::Master, out("UMC", 0)),
        ]);
        let (two, four) = (plan(&rig, &devices, 2), plan(&rig, &devices, 4));
        assert!(two.same_devices(&four), "{two:?}");
        assert_eq!((names(&two.outputs), names(&two.inputs)), (vec!["UMC"], vec!["Xone"]));
        assert!(resolved(&two).deck_inputs[2].is_empty() && !resolved(&four).deck_inputs[2].is_empty());
        assert_eq!((two.problems.as_slice(), four.problems.as_slice()), (&[][..], &[absent("Away")][..]));
    }

    #[test]
    fn plans_that_open_the_same_devices_differ_by_their_cables_only() {
        let umc = [card("UMC404HD", 4, 4)];
        let mut rig = rig([(Source::Master, out("UMC404HD", 0))]);
        let before = plan(&rig, &umc, 2);
        rig.connect(Source::Headphones, out("UMC404HD", 1), 2).unwrap();
        let after = plan(&rig, &umc, 2);
        assert!(before.same_devices(&after) && before != after);
        rig.set_buffer(&umc[0].key, Some(64));
        assert!(!before.same_devices(&plan(&rig, &umc, 2)), "another period");
    }
}

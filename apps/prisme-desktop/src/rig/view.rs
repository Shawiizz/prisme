//! The schematic the page draws, from the rig, the devices plugged in and the plan: what comes
//! into Prisme on its left, the controllers and the inputs of the cards, what it plays on its
//! right.

use crate::dto::{
    AddDto, CableDto, CableKindDto, ColumnDto, ControllerPartDto, EndDto, IconDto, JackDto, MeterDto,
    MixingDto, NodeDeviceDto, NodeDto, NodeKindDto, OfferDto, PortDto, PortStateDto, SchematicDto, SideDto,
};
use prisme_rig::{
    Cable, Context, Controller, Device, DeviceKey, Half, Known, Plan, Rig, Shown, Sink, Source, Span,
};
use std::collections::BTreeSet;

const PRISME: &str = "prisme";
const SIMULATED: &str = "simulated";
/// The mixer, as the controllers drive it.
const MIXER_PORT: &str = "prisme|mixer";

fn outputs_node(key: &DeviceKey) -> String {
    format!("device:{key}:outputs")
}

/// The node of what comes from `key`: its inputs, and what it drives as a controller.
fn inputs_node(key: &DeviceKey) -> String {
    format!("device:{key}:inputs")
}

/// The port a cable on `span` is drawn at: that of its pair, one channel of it or both.
fn pair_name(span: Span) -> String {
    format!("pair{}", span.first / 2)
}

/// The spans of the ports of a side with `channels`: a pair each, the last alone if they are odd.
fn spans(channels: usize) -> impl Iterator<Item = Span> {
    (0..channels.div_ceil(2) as u16).map(move |pair| {
        if 2 * usize::from(pair) + 2 <= channels {
            Span::pair(pair)
        } else {
            Span::mono(2 * pair)
        }
    })
}

/// The id of the port of `source`, on the node that has it.
fn source_port(source: &Source) -> String {
    match source {
        Source::Deck { deck } => format!("{PRISME}|deck{deck}"),
        Source::Master => format!("{PRISME}|master"),
        Source::Headphones => format!("{PRISME}|headphones"),
        Source::Booth => format!("{PRISME}|booth"),
        Source::Input { device, span } => format!("{}|{}", inputs_node(device), pair_name(*span)),
        Source::Simulated => format!("{SIMULATED}|disc"),
    }
}

fn sink_port(sink: &Sink) -> String {
    match sink {
        Sink::Output { device, span } => format!("{}|{}", outputs_node(device), pair_name(*span)),
        Sink::Mixer { deck } => format!("{PRISME}|mixer{deck}"),
        Sink::Deck { deck } => format!("{PRISME}|input{deck}"),
        Sink::Mic => format!("{PRISME}|mic"),
        Sink::Aux => format!("{PRISME}|aux"),
        Sink::Record => format!("{PRISME}|record"),
    }
}

fn part_port(key: &DeviceKey, part: ControllerPartDto) -> String {
    let part = match part {
        ControllerPartDto::Left => "left",
        ControllerPartDto::Centre => "centre",
        ControllerPartDto::Right => "right",
        ControllerPartDto::Whole => "whole",
    };
    format!("{}|{part}", inputs_node(key))
}

fn kind_of(cable: &Cable) -> CableKindDto {
    match (&cable.from, &cable.to) {
        (Source::Master, _) => CableKindDto::Master,
        (Source::Headphones, _) => CableKindDto::Headphones,
        (Source::Booth, _) => CableKindDto::Booth,
        (Source::Deck { .. }, _) => CableKindDto::Deck,
        (Source::Input { .. } | Source::Simulated, Sink::Deck { .. }) => CableKindDto::Deck,
        (Source::Input { .. }, Sink::Record) => CableKindDto::Record,
        (Source::Input { .. } | Source::Simulated, _) => CableKindDto::Live,
    }
}

fn meter_of(source: &Source) -> Option<MeterDto> {
    match source {
        Source::Master => Some(MeterDto::Master),
        Source::Deck { deck } => Some(MeterDto::Deck { deck: usize::from(*deck) }),
        _ => None,
    }
}

/// What is plugged into the pair `span` of a device's outputs where they have no numbers: the
/// computer's own, those of a controller Prisme mixes for (`all_in_one`).
fn jack_of(computer: bool, all_in_one: bool, span: Span) -> Option<JackDto> {
    match span.first / 2 {
        0 if computer => Some(JackDto::Computer),
        0 if all_in_one => Some(JackDto::Speakers),
        1 if all_in_one => Some(JackDto::Headphones),
        _ => None,
    }
}

/// How the decks are heard, by the cables of the decks there are.
pub fn mixing(rig: &Rig, decks: usize) -> MixingDto {
    let of = |d: u8| usize::from(d) < decks;
    let mixed = rig
        .cables
        .iter()
        .filter(|c| matches!((&c.from, &c.to), (Source::Deck { deck }, Sink::Mixer { .. }) if of(*deck)))
        .count();
    let direct = rig
        .cables
        .iter()
        .any(|c| matches!((&c.from, &c.to), (Source::Deck { deck }, Sink::Output { .. }) if of(*deck)));
    match (mixed > 0, direct) {
        (true, true) => MixingDto::Both,
        (false, true) => MixingDto::External,
        _ => MixingDto::Software,
    }
}

/// A part of a controller, and what it drives: decks, the mixer, or both.
struct Part {
    part: ControllerPartDto,
    decks: Vec<u8>,
    mixer: bool,
}

/// The parts of `controller`, with `decks` decks, `mixed` if Prisme mixes some of them: one that is
/// not open drives nothing.
fn parts_of(controller: &Controller, decks: usize, mixed: bool) -> Vec<Part> {
    let mixes = controller.mixes_in_software && mixed;
    let two_sides = controller.sides.iter().any(|side| side.half.is_some());
    let mut parts: Vec<Part> = controller
        .sides
        .iter()
        .map(|side| Part {
            part: match side.half {
                Some(Half::Left) => ControllerPartDto::Left,
                Some(Half::Right) => ControllerPartDto::Right,
                None => ControllerPartDto::Whole,
            },
            decks: side.decks.iter().copied().filter(|&deck| usize::from(deck) < decks).collect(),
            mixer: mixes && !two_sides,
        })
        .collect();
    if mixes && two_sides {
        parts.push(Part { part: ControllerPartDto::Centre, decks: Vec::new(), mixer: true });
    }
    if !controller.open {
        parts.iter_mut().for_each(|part| (part.decks, part.mixer) = (Vec::new(), false));
    }
    parts
}

fn port(id: String, end: EndDto, state: PortStateDto) -> PortDto {
    PortDto { id, end, state, jack: None, meter: None, targets: Vec::new() }
}

/// What the nodes are drawn from.
struct Drawing<'a> {
    rig: &'a Rig,
    devices: &'a [Device],
    plan: &'a Plan,
    ctx: Context,
    mixing: MixingDto,
}

impl Drawing<'_> {
    /// Every controller plugged in, its parts and what they drive.
    fn controllers(&self) -> Vec<(&DeviceKey, Vec<Part>)> {
        let mixed = self.mixing != MixingDto::External;
        let of = |d: &'_ Device| Some(parts_of(d.controller.as_ref()?, self.ctx.decks, mixed));
        self.devices.iter().filter_map(|d| Some((&d.key, of(d)?))).collect()
    }

    /// The state of a port the cables `on` tells are on.
    fn state(&self, on: impl Fn(&Cable) -> bool) -> PortStateDto {
        let on: Vec<&Cable> = self.rig.cables.iter().filter(|c| on(c)).collect();
        match (on.is_empty(), on.iter().any(|c| is_broken(self.plan, c))) {
            (true, _) => PortStateDto::Free,
            (false, true) => PortStateDto::Broken,
            (false, false) => PortStateDto::Linked,
        }
    }

    fn source(&self, source: Source) -> PortDto {
        // the cables of a pair are drawn at its port, those that take one channel of it too
        let state = self.state(|c| match (&c.from, &source) {
            (Source::Input { device: a, span: at }, Source::Input { device: b, span }) => {
                a == b && at.first / 2 == span.first / 2
            }
            (from, source) => from == source,
        });
        let meter = meter_of(&source);
        PortDto { meter, ..port(source_port(&source), EndDto::Source { source }, state) }
    }

    fn sink(&self, sink: Sink) -> PortDto {
        port(sink_port(&sink), EndDto::Sink { sink: sink.clone() }, self.state(|c| c.to == sink))
    }

    fn output(&self, key: &DeviceKey, span: Span, jack: Option<JackDto>) -> PortDto {
        PortDto { jack, ..self.sink(Sink::Output { device: key.clone(), span }) }
    }

    /// A node with no name yet, where the DJ put it.
    fn node(&self, id: String, kind: NodeKindDto, icon: IconDto, column: ColumnDto) -> NodeDto {
        NodeDto {
            position: self.rig.layout.get(&id).copied(),
            id,
            kind,
            name: String::new(),
            icon,
            device: None,
            present: true,
            column,
            ports: Vec::new(),
        }
    }

    /// Prisme: what comes into its decks and its mixer, then what it plays.
    fn prisme(&self) -> NodeDto {
        let decks = 0..self.ctx.decks as u8;
        let controllers = self.controllers();
        let parts = || controllers.iter().flat_map(|(_, parts)| parts);
        let mut ports: Vec<PortDto> = decks
            .clone()
            .map(|deck| {
                let into = self.sink(Sink::Deck { deck });
                let driven = into.state == PortStateDto::Free && parts().any(|p| p.decks.contains(&deck));
                PortDto { state: if driven { PortStateDto::Linked } else { into.state }, ..into }
            })
            .collect();
        if parts().any(|p| p.mixer) {
            ports.push(port(MIXER_PORT.into(), EndDto::Mixer, PortStateDto::Linked));
        }
        let live = [(Shown::Mic, Sink::Mic), (Shown::Aux, Sink::Aux), (Shown::Record, Sink::Record)];
        ports.extend(live.into_iter().filter(|(item, _)| self.rig.shows(*item)).map(|(_, s)| self.sink(s)));
        if self.mixing != MixingDto::Software {
            ports.extend(decks.map(|deck| self.source(Source::Deck { deck })));
        }
        if self.mixing != MixingDto::External {
            ports.push(self.source(Source::Master));
        }
        if self.mixing != MixingDto::External || self.rig.shows(Shown::Headphones) {
            ports.push(self.source(Source::Headphones));
        }
        if self.rig.shows(Shown::Booth) {
            ports.push(self.source(Source::Booth));
        }
        let node = self.node(PRISME.into(), NodeKindDto::Prisme, IconDto::Prisme, ColumnDto::Center);
        NodeDto { name: "Prisme".into(), ports, ..node }
    }

    fn simulated(&self) -> NodeDto {
        let ports = vec![self.source(Source::Simulated)];
        let node = self.node(SIMULATED.into(), NodeKindDto::Simulated, IconDto::Record, ColumnDto::Left);
        NodeDto { ports, ..node }
    }

    /// The nodes of `device`: what comes from it, and what plays on it.
    fn device(&self, device: &Device) -> Vec<NodeDto> {
        let driver = device.driver(self.rig.setup_of(&device.key).driver);
        let (outputs, inputs) = driver.map_or((0, 0), |d| (usize::from(d.outputs), usize::from(d.inputs)));
        let icon = if device.controller.is_some() {
            IconDto::Controller
        } else if device.computer {
            IconDto::Computer
        } else {
            IconDto::Card
        };
        let side = |id: String, side: SideDto, ports: Vec<PortDto>| {
            let column = if side == SideDto::Inputs { ColumnDto::Left } else { ColumnDto::Right };
            NodeDto {
                // the computer's own card goes without saying, and Android names none
                name: if device.computer && (device.built_in || self.ctx.mobile) {
                    String::new()
                } else {
                    device.title().into()
                },
                device: Some(NodeDeviceDto {
                    key: device.key.clone(),
                    side,
                    controller: device.controller.clone(),
                    computer: device.computer,
                }),
                ports,
                ..self.node(id, NodeKindDto::Device, icon, column)
            }
        };
        let mut left: Vec<PortDto> = self
            .controllers()
            .into_iter()
            .filter(|(key, _)| **key == device.key)
            .flat_map(|(_, parts)| parts)
            .map(|Part { part, decks, mixer }| {
                let linked = mixer || !decks.is_empty();
                let state = if linked { PortStateDto::Linked } else { PortStateDto::Free };
                port(part_port(&device.key, part), EndDto::Control { part }, state)
            })
            .collect();
        if self.shows_inputs(device) {
            let input = |span| Source::Input { device: device.key.clone(), span };
            left.extend(spans(inputs).map(|span| self.source(input(span))));
        }
        let right: Vec<PortDto> = (0..outputs / 2)
            .map(|pair| {
                let span = Span::pair(pair as u16);
                self.output(&device.key, span, jack_of(device.computer, device.all_in_one(), span))
            })
            .collect();
        let mut nodes = Vec::new();
        if !right.is_empty() || left.is_empty() {
            nodes.push(side(outputs_node(&device.key), SideDto::Outputs, right));
        }
        if !left.is_empty() {
            nodes.push(side(inputs_node(&device.key), SideDto::Inputs, left));
        }
        nodes
    }

    /// Whether the inputs of `device` are drawn: those of a controller only for what takes them.
    fn shows_inputs(&self, device: &Device) -> bool {
        let live = [Shown::Mic, Shown::Aux, Shown::Record];
        let cabled = |c: &Cable| matches!(&c.from, Source::Input { device: from, .. } if *from == device.key);
        device.controller.is_none()
            || live.into_iter().any(|item| self.rig.shows(item))
            || self.rig.cables.iter().any(cabled)
    }

    /// The nodes of `known`, away: the pairs its cables are on.
    fn away(&self, known: &Known) -> Vec<NodeDto> {
        let pairs = |of: &dyn Fn(&Cable) -> Option<Span>| -> BTreeSet<u16> {
            self.rig.cables.iter().filter_map(of).map(|span| span.first / 2).collect()
        };
        let outputs = pairs(&|c| match &c.to {
            Sink::Output { device, span } if *device == known.key => Some(*span),
            _ => None,
        });
        let inputs = pairs(&|c| match &c.from {
            Source::Input { device, span } if *device == known.key => Some(*span),
            _ => None,
        });
        let icon = if known.all_in_one { IconDto::Controller } else { IconDto::Card };
        let side = |id: String, side: SideDto, column: ColumnDto, ports: Vec<PortDto>| {
            let device = NodeDeviceDto { key: known.key.clone(), side, controller: None, computer: false };
            NodeDto {
                name: known.name.clone(),
                device: Some(device),
                present: false,
                ports,
                ..self.node(id, NodeKindDto::Device, icon, column)
            }
        };
        let right = outputs.into_iter().map(Span::pair);
        let right = right.map(|span| self.output(&known.key, span, jack_of(false, known.all_in_one, span)));
        let input = |span| Source::Input { device: known.key.clone(), span };
        let left = inputs.into_iter().map(|pair| self.source(input(Span::pair(pair))));
        [
            side(outputs_node(&known.key), SideDto::Outputs, ColumnDto::Right, right.collect()),
            side(inputs_node(&known.key), SideDto::Inputs, ColumnDto::Left, left.collect()),
        ]
        .into_iter()
        .filter(|node| !node.ports.is_empty())
        .collect()
    }

    /// Whether a cable can join `a` and `b`.
    fn joins(&self, a: &EndDto, b: &EndDto) -> bool {
        let (from, to) = match (a, b) {
            (EndDto::Source { source }, EndDto::Sink { sink })
            | (EndDto::Sink { sink }, EndDto::Source { source }) => (source.clone(), sink.clone()),
            _ => return false,
        };
        let microphone = matches!((&from, &to), (Source::Input { device, .. }, Sink::Deck { .. })
            if self.devices.iter().any(|d| d.key == *device && self.rig.has_only_a_microphone(d)));
        !microphone && Cable { from, to }.is_valid(self.ctx.decks)
    }

    /// The cables with both their ends on `nodes`: the rig's, then what each controller drives.
    fn cables(&self, nodes: &[NodeDto]) -> Vec<CableDto> {
        let on_the_page: BTreeSet<&str> =
            nodes.iter().flat_map(|n| n.ports.iter().map(|p| p.id.as_str())).collect();
        let laid = self.rig.cables.iter().map(|cable| CableDto {
            id: String::new(),
            from: source_port(&cable.from),
            to: sink_port(&cable.to),
            broken: is_broken(self.plan, cable),
            kind: kind_of(cable),
            cable: Some(cable.clone()),
        });
        let driven = self.controllers().into_iter().flat_map(|(key, parts)| {
            parts.into_iter().flat_map(|Part { part, decks, mixer }| {
                let decks = decks.into_iter().map(|deck| sink_port(&Sink::Deck { deck }));
                let to = decks.map(|to| (to, CableKindDto::Deck));
                let to = to.chain(mixer.then(|| (MIXER_PORT.to_owned(), CableKindDto::Control)));
                let from = part_port(key, part);
                to.map(|(to, kind)| CableDto {
                    id: String::new(),
                    from: from.clone(),
                    to,
                    kind,
                    broken: false,
                    cable: None,
                })
                .collect::<Vec<_>>()
            })
        });
        laid.chain(driven)
            .filter(|c| on_the_page.contains(c.from.as_str()) && on_the_page.contains(c.to.as_str()))
            .map(|c| CableDto { id: format!("{}>{}", c.from, c.to), ..c })
            .collect()
    }
}

/// `nodes`, Prisme first, each column in the order of what its `cables` join on Prisme, so that
/// they cross less.
fn in_order(nodes: Vec<NodeDto>, cables: &[CableDto]) -> Vec<NodeDto> {
    let row = |port: &str| nodes[0].ports.iter().position(|p| p.id == port);
    let first_row = |node: &NodeDto| {
        let on = |end: &str| node.ports.iter().any(|p| p.id == end);
        let joined = cables.iter().filter_map(|c| match (on(&c.from), on(&c.to)) {
            (true, false) => row(&c.to),
            (false, true) => row(&c.from),
            _ => None,
        });
        joined.min()
    };
    let rows: Vec<Option<usize>> = nodes.iter().map(first_row).collect();
    let mut placed: Vec<_> = rows.into_iter().zip(nodes).collect();
    placed[1..].sort_by_key(|(row, _)| (row.is_none(), *row));
    placed.into_iter().map(|(_, node)| node).collect()
}

/// The schematic of `rig` on `devices`, `plan` its plan.
pub fn schematic(rig: &Rig, devices: &[Device], plan: &Plan, ctx: Context) -> SchematicDto {
    let mixing = mixing(rig, ctx.decks);
    let drawing = Drawing { rig, devices, plan, ctx, mixing };

    let mut nodes = vec![drawing.prisme()];
    nodes.extend(rig.shows(Shown::Simulated).then(|| drawing.simulated()));
    nodes.extend(devices.iter().filter(|d| rig.sees(d)).flat_map(|d| drawing.device(d)));
    nodes.extend(rig.absent(devices).filter(|k| rig.uses(&k.key)).flat_map(|k| drawing.away(k)));

    // the ports a cable from each can go to, on the devices that are there
    let there = |node: &&NodeDto| node.present;
    let ends: Vec<(String, EndDto)> = nodes
        .iter()
        .filter(there)
        .flat_map(|n| n.ports.iter().map(|p| (p.id.clone(), p.end.clone())))
        .collect();
    for port in nodes.iter_mut().filter(|n| n.present).flat_map(|n| &mut n.ports) {
        let joined = ends.iter().filter(|(_, end)| drawing.joins(&port.end, end));
        port.targets = joined.map(|(id, _)| id.clone()).collect();
    }

    let cables = drawing.cables(&nodes);
    let nodes = in_order(nodes, &cables);
    let headphones = (mixing == MixingDto::External).then_some(Shown::Headphones);
    let items = [Shown::Booth, Shown::Mic, Shown::Aux, Shown::Record, Shown::Simulated];
    SchematicDto {
        nodes,
        cables,
        add: headphones
            .into_iter()
            .chain(items)
            .map(|item| AddDto { item, added: rig.shows(item) })
            .collect(),
        others: devices.iter().filter(|d| !rig.sees(d) && !d.drivers.is_empty()).map(Device::known).collect(),
        problems: plan.problems.clone(),
        mixing,
        may_mix_outside: mixing != MixingDto::Software || rig.may_mix_outside(devices),
        decks: ctx.decks,
        offers: rig
            .offers(devices, ctx)
            .into_iter()
            .map(|(device, part)| OfferDto { key: device.key.clone(), name: device.title().into(), part })
            .collect(),
    }
}

/// Forgets where the nodes of `device` were put.
pub fn forget_places(rig: &mut Rig, device: &DeviceKey) {
    for node in [outputs_node(device), inputs_node(device)] {
        rig.layout.remove(&node);
    }
}

/// Whether the cable plays or comes in nowhere: the device it goes to is away or not opened, or
/// has not the channels it asks for.
fn is_broken(plan: &Plan, cable: &Cable) -> bool {
    let (endpoints, device, span) = match (&cable.from, &cable.to) {
        (_, Sink::Output { device, span }) => (&plan.outputs, device, span),
        (Source::Input { device, span }, _) => (&plan.inputs, device, span),
        _ => return false,
    };
    endpoints.iter().find(|e| e.device == *device).is_none_or(|e| span.end() > e.channels)
}

#[cfg(test)]
mod tests {
    use super::*;
    use prisme_audio_io::Backend;
    use prisme_rig::{plan, ControllerSide, Driver, Handle};

    const TWO: Context = Context { decks: 2, mobile: false };

    fn driver(outputs: u16, inputs: u16) -> Driver {
        let handle = |side: &str| Handle { id: format!("id-{side}"), name: side.into() };
        Driver {
            backend: Backend::Wasapi,
            output: (outputs > 0).then(|| handle("out")),
            input: (inputs > 0).then(|| handle("in")),
            outputs,
            inputs,
            sample_rate: 48_000,
            buffer_range: None,
        }
    }

    fn card(name: &str, outputs: u16, inputs: u16) -> Device {
        Device {
            key: DeviceKey::new(name),
            name: name.into(),
            drivers: vec![driver(outputs, inputs)],
            controller: None,
            computer: false,
            built_in: false,
        }
    }

    /// A controller Prisme mixes for, a microphone's pair of inputs on its card.
    fn controller(name: &str, outputs: u16) -> Device {
        let side = |half, decks: &[u8]| ControllerSide { half: Some(half), decks: decks.to_vec() };
        let controller = Controller {
            port: Some(name.into()),
            model: name.into(),
            mixes_in_software: true,
            mixes_headphones: false,
            sides: vec![side(Half::Left, &[0, 2]), side(Half::Right, &[1, 3])],
            open: true,
        };
        Device { controller: Some(controller), ..card(name, outputs, 2) }
    }

    fn drawn(rig: &Rig, devices: &[Device]) -> SchematicDto {
        schematic(rig, devices, &plan(rig, devices, TWO), TWO)
    }

    fn node<'a>(schematic: &'a SchematicDto, id: &str) -> &'a NodeDto {
        schematic.nodes.iter().find(|n| n.id == id).unwrap_or_else(|| panic!("no node {id}"))
    }

    fn ports(node: &NodeDto) -> Vec<&str> {
        node.ports.iter().map(|p| p.id.rsplit('|').next().unwrap()).collect()
    }

    fn cable<'a>(schematic: &'a SchematicDto, from: &str, to: &str) -> &'a CableDto {
        schematic
            .cables
            .iter()
            .find(|c| c.from == from && c.to == to)
            .unwrap_or_else(|| panic!("no cable {from} to {to}"))
    }

    #[test]
    fn a_controller_drives_a_deck_by_each_side_and_plays_on_the_speakers_and_the_headphones() {
        let devices = [controller("DDJ-FLX4", 4)];
        let mut rig = Rig::default();
        rig.autowire(&devices, TWO);
        let drawn = drawn(&rig, &devices);
        let ids: Vec<&str> = drawn.nodes.iter().map(|n| n.id.as_str()).collect();
        assert_eq!(ids, ["prisme", "device:DDJ-FLX4:inputs", "device:DDJ-FLX4:outputs"]);
        assert_eq!((drawn.mixing, drawn.may_mix_outside), (MixingDto::Software, false));
        assert_eq!(ports(node(&drawn, "prisme")), ["input0", "input1", "mixer", "master", "headphones"]);
        let driving = node(&drawn, "device:DDJ-FLX4:inputs");
        assert_eq!(driving.column, ColumnDto::Left);
        assert_eq!(ports(driving), ["left", "right", "centre"], "its microphone is not asked for");
        let speakers = node(&drawn, "device:DDJ-FLX4:outputs");
        assert_eq!(speakers.column, ColumnDto::Right);
        let jacks: Vec<_> = speakers.ports.iter().map(|p| p.jack).collect();
        assert_eq!(jacks, [Some(JackDto::Speakers), Some(JackDto::Headphones)]);
        let laid: Vec<_> = drawn.cables.iter().map(|c| (c.id.as_str(), c.kind, c.cable.is_some())).collect();
        assert_eq!(
            laid,
            [
                ("prisme|master>device:DDJ-FLX4:outputs|pair0", CableKindDto::Master, true),
                ("prisme|headphones>device:DDJ-FLX4:outputs|pair1", CableKindDto::Headphones, true),
                ("device:DDJ-FLX4:inputs|left>prisme|input0", CableKindDto::Deck, false),
                ("device:DDJ-FLX4:inputs|right>prisme|input1", CableKindDto::Deck, false),
                ("device:DDJ-FLX4:inputs|centre>prisme|mixer", CableKindDto::Control, false),
            ]
        );
        assert!(drawn.nodes.iter().flat_map(|n| &n.ports).all(|p| p.state == PortStateDto::Linked));
        assert!(drawn.cables.iter().all(|c| !c.broken) && drawn.problems.is_empty());
    }

    #[test]
    fn a_controller_drives_the_decks_there_are_and_none_while_it_is_not_open() {
        let mut flx10 = controller("DDJ-FLX10", 4);
        let rig = Rig::default();
        let driven = |device: &Device, decks: usize| -> Vec<String> {
            let ctx = Context { decks, ..TWO };
            let devices = std::slice::from_ref(device);
            let drawn = schematic(&rig, devices, &plan(&rig, devices, ctx), ctx);
            drawn.cables.into_iter().map(|c| c.to).collect()
        };
        assert_eq!(driven(&flx10, 2), ["prisme|input0", "prisme|input1", MIXER_PORT]);
        assert_eq!(
            driven(&flx10, 4),
            ["prisme|input0", "prisme|input2", "prisme|input1", "prisme|input3", MIXER_PORT]
        );
        flx10.controller.as_mut().unwrap().open = false;
        assert!(driven(&flx10, 4).is_empty());
    }

    #[test]
    fn a_controller_all_in_one_block_drives_all_it_does_by_one_port() {
        let mut pad = controller("Pad", 0);
        pad.drivers.clear();
        pad.controller.as_mut().unwrap().sides = vec![ControllerSide { half: None, decks: vec![0, 1] }];
        let rig = Rig::default();
        let drawn = drawn(&rig, std::slice::from_ref(&pad));
        assert_eq!(ports(node(&drawn, "device:Pad:inputs")), ["whole"]);
        assert!(drawn.nodes.iter().all(|n| n.id != "device:Pad:outputs"), "it has no sound");
        let to: Vec<&str> = drawn.cables.iter().map(|c| c.to.as_str()).collect();
        assert_eq!(to, ["prisme|input0", "prisme|input1", MIXER_PORT]);
    }

    #[test]
    fn a_controllers_microphone_is_drawn_for_what_takes_it_and_goes_into_no_deck() {
        let devices = [controller("DDJ-FLX4", 4)];
        let mut rig = Rig::default();
        rig.autowire(&devices, TWO);
        rig.show(Shown::Mic);
        let drawn = drawn(&rig, &devices);
        let inputs = node(&drawn, "device:DDJ-FLX4:inputs");
        assert_eq!(ports(inputs), ["left", "right", "centre", "pair0"]);
        assert_eq!(inputs.ports[3].targets, ["prisme|mic"]);
    }

    #[test]
    fn the_computer_has_one_output_and_a_name_where_its_sound_is_not_its_own_cards() {
        let own = Device { computer: true, built_in: true, ..card("Speakers (Realtek)", 2, 0) };
        let headset = Device { built_in: false, name: "WH-1000XM4".into(), ..own.clone() };
        let phone = Context { mobile: true, ..TWO };
        for (device, ctx, name) in [(&own, TWO, ""), (&headset, TWO, "WH-1000XM4"), (&headset, phone, "")] {
            let (rig, devices) = (Rig::default(), std::slice::from_ref(device));
            let drawn = schematic(&rig, devices, &plan(&rig, devices, ctx), ctx);
            let computer = node(&drawn, "device:Speakers (Realtek):outputs");
            assert_eq!(computer.name, name);
            assert!(computer.icon == IconDto::Computer && computer.device.as_ref().unwrap().computer);
            assert_eq!(computer.ports.iter().map(|p| p.jack).collect::<Vec<_>>(), [Some(JackDto::Computer)]);
        }
    }

    #[test]
    fn the_dj_is_asked_about_a_device_made_for_djs_and_told_what_it_would_do() {
        let speakers = card("Speakers", 2, 0);
        let mut rig = Rig::default();
        rig.autowire(std::slice::from_ref(&speakers), TWO);
        let devices = [speakers, controller("DDJ-FLX4", 4), card("UMC", 4, 4)];
        let offers =
            |rig: &Rig| drawn(rig, &devices).offers.into_iter().map(|o| (o.name, o.part)).collect::<Vec<_>>();
        let sound = prisme_rig::Part::Sound;
        assert_eq!(offers(&rig), [("DDJ-FLX4".into(), sound), ("UMC".into(), sound)]);
        rig.autowire(&devices, TWO);
        assert_eq!(offers(&rig), [("UMC".into(), prisme_rig::Part::Inputs)], "the controller mixes");
    }

    #[test]
    fn a_cable_is_broken_where_it_plays_nowhere_and_the_others_to_the_same_device_are_not() {
        let devices = [card("Pair", 2, 0), card("Four", 4, 4)];
        let mut rig = Rig::default();
        let to = |device: &str, pair| Sink::Output { device: DeviceKey::new(device), span: Span::pair(pair) };
        rig.connect(Source::Master, to("Pair", 0), 2).unwrap();
        rig.connect(Source::Headphones, to("Four", 1), 2).unwrap();
        rig.connect(Source::Booth, to("Gone", 0), 2).unwrap();
        rig.observe(&[card("Gone", 2, 0)]);
        let wanted = plan(&rig, &devices, TWO);
        let broken = |plan: &Plan, from: &str| {
            schematic(&rig, &devices, plan, TWO).cables.iter().find(|c| c.from == from).map(|c| c.broken)
        };
        assert_eq!(broken(&wanted, "prisme|master"), Some(false));
        assert_eq!(broken(&wanted, "prisme|headphones"), Some(false));
        assert_eq!(broken(&wanted, "prisme|booth"), Some(true), "the device is away");
        let one = wanted.limited(1, 0);
        assert_eq!(broken(&one, "prisme|master"), Some(false));
        assert_eq!(broken(&one, "prisme|headphones"), Some(true), "the device is not opened");
    }

    #[test]
    fn a_port_lists_the_ports_a_cable_from_it_can_go_to() {
        let devices = [card("UMC", 4, 4)];
        let mut rig = Rig::default();
        rig.show(Shown::Mic);
        rig.reveal(&DeviceKey::new("UMC"));
        let drawn = drawn(&rig, &devices);
        let prisme = node(&drawn, "prisme");
        let master = prisme.ports.iter().find(|p| p.id == "prisme|master").unwrap();
        assert_eq!(master.targets, ["device:UMC:outputs|pair0", "device:UMC:outputs|pair1"]);
        let input = node(&drawn, "device:UMC:inputs")
            .ports
            .iter()
            .find(|p| p.id == "device:UMC:inputs|pair0")
            .unwrap();
        assert_eq!(input.targets, ["prisme|input0", "prisme|input1", "prisme|mic"]);
        let deck = prisme.ports.iter().find(|p| p.id == "prisme|input0").unwrap();
        assert_eq!(deck.targets, ["device:UMC:inputs|pair0", "device:UMC:inputs|pair1"]);
    }

    #[test]
    fn an_external_mixer_shows_the_decks_outputs_instead_of_the_master() {
        let devices = [card("UMC", 4, 4)];
        let mut rig = Rig::default();
        rig.autowire(&devices, TWO);
        let drawn = drawn(&rig, &devices);
        assert_eq!((drawn.mixing, drawn.may_mix_outside), (MixingDto::External, true));
        assert_eq!(ports(node(&drawn, "prisme")), ["input0", "input1", "deck0", "deck1"]);
        assert_eq!(cable(&drawn, "prisme|deck1", "device:UMC:outputs|pair1").kind, CableKindDto::Deck);
        assert_eq!(drawn.add[0].item, Shown::Headphones, "they are plugged into the mixer");
        rig.show(Shown::Headphones);
        let drawn = self::drawn(&rig, &devices);
        assert_eq!(ports(node(&drawn, "prisme")).last(), Some(&"headphones"));
    }

    #[test]
    fn the_faders_of_a_controller_drive_no_external_mixer() {
        let umc = card("UMC", 4, 4);
        let mut rig = Rig::default();
        rig.autowire(std::slice::from_ref(&umc), TWO);
        let devices = [umc, controller("DDJ-FLX4", 4)];
        let external = drawn(&rig, &devices);
        assert_eq!(ports(node(&external, "device:DDJ-FLX4:inputs")), ["left", "right"]);
        rig.set_style(prisme_rig::Style::Software, &devices, TWO);
        let software = drawn(&rig, &devices);
        assert!(software.may_mix_outside, "the sound is on the interface");
        assert_eq!(ports(node(&software, "device:DDJ-FLX4:inputs")), ["left", "right", "centre"]);
    }

    #[test]
    fn a_device_away_is_a_ghost_with_its_cables_broken() {
        let umc = card("UMC", 4, 4);
        let mut rig = Rig::default();
        rig.autowire(std::slice::from_ref(&umc), TWO);
        let flx4 = controller("DDJ-FLX4", 4);
        let drawn = drawn(&rig, std::slice::from_ref(&flx4));
        let ghost = node(&drawn, "device:UMC:outputs");
        assert!(!ghost.present);
        assert_eq!(ghost.ports.len(), 2, "the pairs cabled");
        assert!(ghost.ports.iter().all(|p| p.state == PortStateDto::Broken && p.targets.is_empty()));
        assert!(!node(&drawn, "device:UMC:inputs").present);
        assert!(drawn.cables.iter().any(|c| c.broken && c.from == "prisme|deck0"));
        assert!(!drawn.problems.is_empty());
    }

    #[test]
    fn a_controller_away_keeps_its_name_and_what_is_plugged_into_it() {
        let mut rig = Rig::default();
        rig.autowire(&[controller("DDJ-FLX4", 4)], TWO);
        rig.observe(&[card("DDJ-FLX4", 4, 2)]);
        let drawn = drawn(&rig, &[]);
        let ghost = node(&drawn, "device:DDJ-FLX4:outputs");
        assert!(!ghost.present && ghost.icon == IconDto::Controller, "its MIDI left before its card");
        let jacks: Vec<_> = ghost.ports.iter().map(|p| p.jack).collect();
        assert_eq!(jacks, [Some(JackDto::Speakers), Some(JackDto::Headphones)]);
    }

    #[test]
    fn one_channel_of_a_pair_is_drawn_at_its_port_and_an_odd_channel_has_its_own() {
        let devices = [card("Desk", 0, 4), card("USB microphone", 0, 1)];
        let mut rig = Rig::default();
        for device in &devices {
            rig.reveal(&device.key);
        }
        let input = |device: &str, span| Source::Input { device: DeviceKey::new(device), span };
        rig.connect(input("Desk", Span::mono(3)), Sink::Mic, 2).unwrap();
        rig.connect(input("Desk", Span::pair(0)), Sink::Record, 2).unwrap();
        let drawn = drawn(&rig, &devices);
        assert_eq!(cable(&drawn, "device:Desk:inputs|pair1", "prisme|mic").kind, CableKindDto::Live);
        assert_eq!(cable(&drawn, "device:Desk:inputs|pair0", "prisme|record").kind, CableKindDto::Record);
        let desk = node(&drawn, "device:Desk:inputs");
        assert_eq!(desk.ports.len(), 2);
        assert!(desk.ports.iter().all(|p| p.state == PortStateDto::Linked));
        let alone = &node(&drawn, "device:USB microphone:inputs").ports;
        assert_eq!(alone.len(), 1);
        assert_eq!(alone[0].targets, ["prisme|mic"], "a deck and a recording take a pair");
    }

    #[test]
    fn a_column_is_in_the_order_of_what_plays_on_it() {
        let devices = [controller("A", 4), card("B", 2, 0), card("C", 4, 0)];
        let mut rig = Rig::default();
        let to = |device: &str| Sink::Output { device: DeviceKey::new(device), span: Span::pair(0) };
        rig.connect(Source::Deck { deck: 0 }, to("C"), 2).unwrap();
        rig.connect(Source::Deck { deck: 1 }, to("B"), 2).unwrap();
        let drawn = drawn(&rig, &devices);
        let names: Vec<&str> = drawn.nodes.iter().map(|n| n.name.as_str()).collect();
        assert_eq!(names, ["Prisme", "A", "C", "B", "A"], "the controller nothing plays on comes last");
    }

    #[test]
    fn the_devices_nothing_is_cabled_to_are_listed_not_drawn() {
        let devices = [card("UMC", 4, 4), card("HDMI", 2, 0)];
        let mut rig = Rig::default();
        rig.connect(Source::Master, Sink::Output { device: DeviceKey::new("UMC"), span: Span::pair(0) }, 2)
            .unwrap();
        let drawn = drawn(&rig, &devices);
        assert!(drawn.nodes.iter().all(|n| n.id != "device:HDMI:outputs"));
        assert_eq!(drawn.others.iter().map(|k| k.name.as_str()).collect::<Vec<_>>(), ["HDMI"]);
        rig.reveal(&DeviceKey::new("HDMI"));
        let drawn = self::drawn(&rig, &devices);
        assert!(drawn.nodes.iter().any(|n| n.id == "device:HDMI:outputs") && drawn.others.is_empty());
    }

    #[test]
    fn what_the_dj_added_is_on_the_schematic_and_in_the_menu() {
        let devices = [card("UMC", 4, 4)];
        let mut rig = Rig::default();
        rig.show(Shown::Booth);
        rig.show(Shown::Simulated);
        let drawn = drawn(&rig, &devices);
        assert!(node(&drawn, "prisme").ports.iter().any(|p| p.id == "prisme|booth"));
        assert!(drawn.nodes.iter().any(|n| n.kind == NodeKindDto::Simulated));
        let added: Vec<Shown> = drawn.add.iter().filter(|a| a.added).map(|a| a.item).collect();
        assert_eq!(added, [Shown::Booth, Shown::Simulated]);
    }
}

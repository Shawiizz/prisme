//! The schematic the page draws, from the rig, the devices plugged in and the plan: every device
//! there is, with all it has, whether a cable goes to it or not. What comes into Prisme is on its
//! left, what it can play on, on its right.

use super::discovery::added_by;
use crate::dto::{
    CableDto, CableKindDto, ColumnDto, EndDto, IconDto, JackDto, MeterDto, NodeDeviceDto, NodeDto,
    NodeKindDto, PortDto, PortStateDto, SchematicDto,
};
use prisme_rig::{
    Access, Cable, ControlPart, Device, DeviceKey, Plan, Rig, Side, Sink, Source, Span, Stream,
};

const PRISME: &str = "prisme";
const SIMULATED: &str = "simulated";

fn node_of(key: &DeviceKey, side: Side) -> String {
    match side {
        Side::Inputs => format!("device:{key}:inputs"),
        Side::Outputs => format!("device:{key}:outputs"),
    }
}

fn computer_node(side: Side) -> &'static str {
    match side {
        Side::Inputs => "computer:inputs",
        Side::Outputs => "computer:outputs",
    }
}

fn part_name(part: ControlPart) -> String {
    match part {
        ControlPart::Deck { deck } => format!("deck{deck}"),
        ControlPart::Mixer => "mixer".into(),
    }
}

/// What a cable carries.
fn kind_of(cable: &Cable) -> CableKindDto {
    match (&cable.from, &cable.to) {
        (Source::Master, _) => CableKindDto::Master,
        (Source::Headphones, _) => CableKindDto::Headphones,
        (Source::Booth, _) => CableKindDto::Booth,
        (Source::Deck { .. }, _) | (_, Sink::Deck { .. }) => CableKindDto::Deck,
        (Source::Control { .. }, _) => CableKindDto::Control,
        (_, Sink::Record) => CableKindDto::Record,
        _ => CableKindDto::Live,
    }
}

/// What is plugged into the channels `span` of `device`, of a side with `channels`: into a controller
/// Prisme mixes for, its speakers and its headphones, and the microphone where that is all that comes
/// in; into a phone, which has no name for what it plays on.
fn jack_of(device: &Device, side: Side, span: Span, channels: usize) -> Option<JackDto> {
    if device.computer && device.name.is_empty() {
        return Some(JackDto::Phone);
    }
    device.controller.as_ref().filter(|c| c.mixes_in_software)?;
    match (side, span.first) {
        (Side::Outputs, 0) => Some(JackDto::Speakers),
        (Side::Outputs, 2) => Some(JackDto::Headphones),
        (Side::Inputs, 0) if channels <= 2 => Some(JackDto::Microphone),
        _ => None,
    }
}

/// What the nodes are drawn from.
struct Drawing<'a> {
    rig: &'a Rig,
    devices: &'a [Device],
    plan: &'a Plan,
    decks: usize,
}

impl Drawing<'_> {
    /// Whether `cable` plays, comes in or drives nowhere: its device is away or is not opened, or has
    /// not the channels it asks for.
    fn is_broken(&self, cable: &Cable) -> bool {
        let opened = |key: &DeviceKey, span: Span, side: Side| {
            let device = self.devices.iter().find(|d| d.key == *key);
            let endpoints = match side {
                Side::Inputs => &self.plan.inputs,
                Side::Outputs => &self.plan.outputs,
            };
            let driver = device.and_then(|d| d.driver(self.rig.setup_of(key).driver));
            driver.and_then(|d| d.stream_at(side, span)).is_some_and(|(stream, _)| {
                endpoints.iter().any(|e| e.device == *key && e.handle == stream.handle)
            })
        };
        match (&cable.from, &cable.to) {
            (_, Sink::Output { device, span }) => !opened(device, *span, Side::Outputs),
            (Source::Input { device, span }, _) => !opened(device, *span, Side::Inputs),
            (Source::Control { controller, .. }, _) => {
                let mut controllers = self.devices.iter().filter_map(|d| d.controller.as_ref());
                let there = controllers.find(|c| c.key == *controller && c.port.is_some());
                there.is_none_or(|c| matches!(c.access, Access::Held | Access::Off))
            }
            _ => false,
        }
    }

    fn port(&self, id: String, end: EndDto) -> PortDto {
        let meter = match &end {
            EndDto::Source { source: Source::Master } => Some(MeterDto::Master),
            EndDto::Source { source: Source::Deck { deck } } => {
                Some(MeterDto::Deck { deck: usize::from(*deck) })
            }
            _ => None,
        };
        PortDto {
            id,
            end,
            jack: None,
            name: None,
            card: None,
            device: None,
            state: PortStateDto::Free,
            meter,
            targets: Vec::new(),
        }
    }

    fn source(&self, id: String, source: Source) -> PortDto {
        self.port(id, EndDto::Source { source })
    }

    fn sink(&self, id: String, sink: Sink) -> PortDto {
        self.port(id, EndDto::Sink { sink })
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
            added: false,
            column,
            ports: Vec::new(),
        }
    }

    /// Prisme: what comes into its decks and its mixer, then what it plays.
    fn prisme(&self) -> NodeDto {
        let id = |name: &str| format!("{PRISME}|{name}");
        let decks = || 0..self.decks as u8;
        let mut ports: Vec<PortDto> =
            decks().map(|deck| self.sink(id(&format!("input{deck}")), Sink::Deck { deck })).collect();
        ports.extend([
            self.sink(id("mixer"), Sink::Mixer),
            self.sink(id("mic"), Sink::Mic),
            self.sink(id("aux"), Sink::Aux),
            self.sink(id("record"), Sink::Record),
        ]);
        ports.extend(decks().map(|deck| self.source(id(&format!("deck{deck}")), Source::Deck { deck })));
        ports.extend([
            self.source(id("master"), Source::Master),
            self.source(id("headphones"), Source::Headphones),
            self.source(id("booth"), Source::Booth),
        ]);
        let node = self.node(PRISME.into(), NodeKindDto::Prisme, IconDto::Prisme, ColumnDto::Center);
        NodeDto { name: "Prisme".into(), ports, ..node }
    }

    fn simulated(&self) -> NodeDto {
        let ports = vec![self.source(format!("{SIMULATED}|disc"), Source::Simulated)];
        let node = self.node(SIMULATED.into(), NodeKindDto::Simulated, IconDto::Record, ColumnDto::Left);
        NodeDto { ports, added: true, ..node }
    }

    /// The channels of a side of `device`, those of a card named by the numbers they have on it.
    fn channels(&self, device: &Device, side: Side) -> Vec<PortDto> {
        let Some(driver) = device.driver(self.rig.setup_of(&device.key).driver) else { return Vec::new() };
        let channels = driver.channels(side);
        let spans = driver.spans(side);
        let alone = |stream: &Stream| spans.iter().filter(|(_, s)| *s == stream).count() == 1;
        let ports = spans.iter().map(|&(span, stream)| {
            let id = format!("{}|{}", node_of(&device.key, side), span.first);
            let key = device.key.clone();
            let port = match side {
                Side::Inputs => self.source(id, Source::Input { device: key.clone(), span }),
                Side::Outputs => self.sink(id, Sink::Output { device: key.clone(), span }),
            };
            let named = device.computer || (driver.backend.is_the_systems() && alone(stream));
            let name = if device.computer { &device.name } else { &stream.name };
            PortDto {
                jack: jack_of(device, side, span, channels),
                name: Some(name.clone()).filter(|name| named && !name.is_empty()),
                card: device.card.clone(),
                device: device.computer.then_some(key),
                ..port
            }
        });
        ports.collect()
    }

    /// The parts of the controller that comes with `device`.
    fn parts(&self, device: &Device) -> Vec<PortDto> {
        let Some(controller) = &device.controller else { return Vec::new() };
        let decks = controller.decks.iter().map(|&deck| ControlPart::Deck { deck });
        let parts = decks.chain(controller.mixer.then_some(ControlPart::Mixer));
        let port = |part| {
            let source = Source::Control { controller: controller.key.clone(), part };
            self.source(format!("control:{}|{}", controller.key, part_name(part)), source)
        };
        parts.map(port).collect()
    }

    /// The node of a side of `device`, a card or a controller.
    fn device(&self, device: &Device, side: Side, ports: Vec<PortDto>) -> NodeDto {
        let icon = if device.controller.is_some() { IconDto::Controller } else { IconDto::Card };
        let column = if side == Side::Inputs { ColumnDto::Left } else { ColumnDto::Right };
        let there = device.controller.as_ref().is_some_and(|c| c.port.is_some());
        let usual = || self.rig.usual_cables(device, self.devices, self.decks);
        let cables = there && side == Side::Inputs && usual().iter().any(|c| c.is_valid(self.decks));
        let mut known = self.rig.known.iter().filter(|k| k.key == device.key);
        NodeDto {
            added: known.any(|k| added_by(self.rig, k).is_some()),
            name: device.title().into(),
            device: Some(NodeDeviceDto {
                key: device.key.clone(),
                side,
                controller: device.controller.clone(),
                cables,
            }),
            ports,
            ..self.node(node_of(&device.key, side), NodeKindDto::Device, icon, column)
        }
    }

    fn computer(&self, side: Side, ports: Vec<PortDto>) -> NodeDto {
        let column = if side == Side::Inputs { ColumnDto::Left } else { ColumnDto::Right };
        let id = computer_node(side).to_owned();
        NodeDto { ports, ..self.node(id, NodeKindDto::Computer, IconDto::Computer, column) }
    }

    /// The nodes of the devices: what comes from each, and what plays on it, the computer's together
    /// after the others.
    fn plugged_in(&self) -> Vec<NodeDto> {
        let mut nodes = Vec::new();
        for side in [Side::Inputs, Side::Outputs] {
            for device in self.devices.iter().filter(|d| !d.computer) {
                let mut ports = if side == Side::Inputs { self.parts(device) } else { Vec::new() };
                ports.extend(self.channels(device, side));
                // one Prisme does not know is there with nothing to cable
                let unknown = device.drivers.is_empty() && side == Side::Inputs;
                if !ports.is_empty() || unknown {
                    nodes.push(self.device(device, side, ports));
                }
            }
            let own = self.devices.iter().filter(|d| d.computer).flat_map(|d| self.channels(d, side));
            let ports: Vec<PortDto> = own.collect();
            if !ports.is_empty() {
                nodes.push(self.computer(side, ports));
            }
        }
        nodes
    }

    /// Adds to `nodes` the ports of the devices away that have cables: theirs only, on nodes of their
    /// own, or on the computer's.
    fn add_the_missing(&self, nodes: &mut Vec<NodeDto>) {
        let known = self.rig.away(self.devices);
        for away in known.iter().map(|known| known.away()) {
            for side in [Side::Inputs, Side::Outputs] {
                let mut ports: Vec<PortDto> = Vec::new();
                for cable in &self.rig.cables {
                    let port = match (&cable.from, &cable.to, side) {
                        (_, Sink::Output { device, span }, Side::Outputs) if *device == away.key => {
                            self.sink(format!("{}|{}", node_of(device, side), span.first), cable.to.clone())
                        }
                        (Source::Input { device, span }, _, Side::Inputs) if *device == away.key => {
                            let first = span.first - span.first % 2;
                            self.source(format!("{}|{first}", node_of(device, side)), cable.from.clone())
                        }
                        _ => continue,
                    };
                    if ports.iter().all(|p| p.id != port.id) {
                        let span = match &port.end {
                            EndDto::Source { source: Source::Input { span, .. } }
                            | EndDto::Sink { sink: Sink::Output { span, .. } } => *span,
                            _ => continue,
                        };
                        ports.push(PortDto {
                            jack: jack_of(&away, side, span, 0),
                            name: away.computer.then(|| away.name.clone()),
                            card: away.card.clone(),
                            device: away.computer.then(|| away.key.clone()),
                            ..port
                        });
                    }
                }
                ports.sort_by(|a, b| a.id.cmp(&b.id));
                if side == Side::Inputs {
                    let cabled = |p: &PortDto| {
                        matches!(&p.end, EndDto::Source { source }
                        if self.rig.cables.iter().any(|c| c.from == *source))
                    };
                    let parts = self.parts(&away).into_iter().filter(cabled);
                    ports.splice(0..0, parts);
                }
                if ports.is_empty() {
                    continue;
                }
                let computer = nodes.iter_mut().find(|n| n.id == computer_node(side));
                match computer.filter(|_| away.computer) {
                    Some(node) => node.ports.extend(ports),
                    None if away.computer => nodes.push(self.computer(side, ports)),
                    None => nodes.push(NodeDto {
                        present: false,
                        added: false,
                        ..self.device(&away, side, ports)
                    }),
                }
            }
        }
    }

    /// Whether a cable can join `a` and `b`.
    fn joins(&self, a: &EndDto, b: &EndDto) -> bool {
        match (a, b) {
            (EndDto::Source { source }, EndDto::Sink { sink })
            | (EndDto::Sink { sink }, EndDto::Source { source }) => {
                Cable { from: source.clone(), to: sink.clone() }.is_valid(self.decks)
            }
            _ => false,
        }
    }
}

/// The port of `nodes` the end `end` of a cable is drawn at: one channel of a pair, at the pair's.
fn port_at<'n>(nodes: &'n [NodeDto], end: &EndDto) -> Option<&'n str> {
    let on = |port: &EndDto| match (port, end) {
        (
            EndDto::Source { source: Source::Input { device, span } },
            EndDto::Source { source: Source::Input { device: wanted, span: part } },
        ) => device == wanted && span.contains(*part),
        _ => port == end,
    };
    nodes.iter().flat_map(|n| &n.ports).find(|p| on(&p.end)).map(|p| p.id.as_str())
}

/// The schematic of `rig` on `devices`, `plan` its plan.
pub fn schematic(rig: &Rig, devices: &[Device], plan: &Plan) -> SchematicDto {
    let drawing = Drawing { rig, devices, plan, decks: plan.decks };
    let simulated = rig.simulated || rig.cables.iter().any(|c| c.from == Source::Simulated);
    let mut nodes = vec![drawing.prisme()];
    nodes.extend(simulated.then(|| drawing.simulated()));
    nodes.extend(drawing.plugged_in());
    drawing.add_the_missing(&mut nodes);

    let ends: Vec<(String, EndDto)> = nodes
        .iter()
        .filter(|n| n.present)
        .flat_map(|n| n.ports.iter().map(|p| (p.id.clone(), p.end.clone())))
        .collect();
    let cables: Vec<CableDto> = rig
        .cables
        .iter()
        .filter(|cable| cable.is_valid(plan.decks))
        .filter_map(|cable| {
            let from = port_at(&nodes, &EndDto::Source { source: cable.from.clone() })?.to_owned();
            let to = port_at(&nodes, &EndDto::Sink { sink: cable.to.clone() })?.to_owned();
            Some(CableDto {
                id: format!("{from}>{to}"),
                kind: kind_of(cable),
                broken: drawing.is_broken(cable),
                cable: cable.clone(),
                from,
                to,
            })
        })
        .collect();
    for node in &mut nodes {
        for port in &mut node.ports {
            let own = || cables.iter().filter(|c| c.from == port.id || c.to == port.id);
            port.state = match own().next() {
                None => PortStateDto::Free,
                Some(_) if own().any(|c| c.broken) => PortStateDto::Broken,
                Some(_) => PortStateDto::Linked,
            };
            if node.present {
                let joined = ends.iter().filter(|(_, end)| drawing.joins(&port.end, end));
                port.targets = joined.map(|(id, _)| id.clone()).collect();
            }
        }
    }
    SchematicDto {
        nodes,
        heard: cables.iter().any(|c| matches!(c.cable.to, Sink::Output { .. })),
        cables,
        problems: plan.problems.clone(),
        mixed_outside: plan.mixed_outside,
        decks: plan.decks,
    }
}

/// Forgets where the nodes of `device` were put.
pub fn forget_places(rig: &mut Rig, device: &DeviceKey) {
    for side in [Side::Inputs, Side::Outputs] {
        rig.layout.remove(&node_of(device, side));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use prisme_audio_io::Backend;
    use prisme_rig::testing::{card, controller, of_the_computer, stream};
    use prisme_rig::{plan, Problem};

    fn rig(cables: impl IntoIterator<Item = (Source, Sink)>) -> Rig {
        let mut rig = Rig::default();
        for (from, to) in cables {
            rig.connect(from, to, 4).unwrap();
        }
        rig
    }

    fn drawn(rig: &Rig, devices: &[Device]) -> SchematicDto {
        schematic(rig, devices, &plan(rig, devices, 2))
    }

    fn node<'a>(schematic: &'a SchematicDto, id: &str) -> &'a NodeDto {
        schematic.nodes.iter().find(|n| n.id == id).unwrap_or_else(|| panic!("no node {id}"))
    }

    fn port<'a>(schematic: &'a SchematicDto, id: &str) -> &'a PortDto {
        let mut ports = schematic.nodes.iter().flat_map(|n| &n.ports);
        ports.find(|p| p.id == id).unwrap_or_else(|| panic!("no port {id}"))
    }

    fn ports(node: &NodeDto) -> Vec<&str> {
        node.ports.iter().map(|p| p.id.rsplit('|').next().unwrap()).collect()
    }

    fn out(device: &str, pair: u16) -> Sink {
        Sink::Output { device: DeviceKey::new(device), span: Span::pair(pair) }
    }

    fn input(device: &str, span: Span) -> Source {
        Source::Input { device: DeviceKey::new(device), span }
    }

    fn control(controller: &str, part: ControlPart) -> Source {
        Source::Control { controller: DeviceKey::new(controller), part }
    }

    #[test]
    fn everything_there_is_is_drawn_and_nothing_is_cabled() {
        let devices = [
            controller("DDJ-FLX4", 4),
            card("UMC", 4, 4),
            of_the_computer("Speakers", 2, 0),
            of_the_computer("CABLE Input", 2, 0),
            of_the_computer("CABLE Output", 0, 2),
        ];
        let drawn = drawn(&Rig::default(), &devices);
        let ids: Vec<_> = drawn.nodes.iter().map(|n| (n.id.as_str(), ports(n))).collect();
        assert_eq!(
            ids,
            [
                (
                    "prisme",
                    vec![
                        "input0",
                        "input1",
                        "mixer",
                        "mic",
                        "aux",
                        "record",
                        "deck0",
                        "deck1",
                        "master",
                        "headphones",
                        "booth"
                    ]
                ),
                ("device:DDJ-FLX4:inputs", vec!["deck0", "deck1", "mixer", "0"]),
                ("device:UMC:inputs", vec!["0", "2"]),
                ("computer:inputs", vec!["0"]),
                ("device:DDJ-FLX4:outputs", vec!["0", "2"]),
                ("device:UMC:outputs", vec!["0", "2"]),
                ("computer:outputs", vec!["0", "0"]),
            ]
        );
        assert!(drawn.cables.is_empty() && drawn.problems.is_empty() && !drawn.heard);
        assert!(drawn.nodes.iter().flat_map(|n| &n.ports).all(|p| p.state == PortStateDto::Free));
        let computer = &node(&drawn, "computer:outputs").ports;
        let names: Vec<_> = computer.iter().map(|p| (p.name.as_deref(), p.card.as_deref())).collect();
        assert_eq!(names, [(Some("Speakers"), Some("Chipset")), (Some("CABLE Input"), Some("Chipset"))]);
        assert_eq!(computer[1].device, Some(DeviceKey::new("CABLE Input")), "each has its settings");
    }

    #[test]
    fn a_controller_offers_its_usual_cables_while_it_lacks_one() {
        let devices = [controller("DDJ-FLX4", 4), card("UMC", 4, 4)];
        let offered = |rig: &Rig, devices: &[Device]| -> Vec<String> {
            let offers = |n: &&NodeDto| n.device.as_ref().is_some_and(|d| d.cables);
            drawn(rig, devices).nodes.iter().filter(offers).map(|n| n.id.clone()).collect()
        };
        let mut rig = Rig::default();
        assert_eq!(offered(&rig, &devices), ["device:DDJ-FLX4:inputs"]);
        rig.cable_those_met(&devices, 2);
        assert!(offered(&rig, &devices).is_empty());
        rig.disconnect(&Source::Headphones, &out("DDJ-FLX4", 1));
        assert_eq!(offered(&rig, &devices), ["device:DDJ-FLX4:inputs"]);
        rig.observe(&devices);
        assert!(offered(&rig, &devices[1..]).is_empty(), "away, it can be given none");
    }

    #[test]
    fn a_controllers_channels_are_called_by_what_is_plugged_there_a_cards_by_their_numbers() {
        let mut headset = card("WH-1000XM4", 2, 0);
        headset.drivers[0].outputs = vec![stream("Headphones", 2)];
        let mut scarlett = card("Scarlett", 0, 0);
        scarlett.drivers[0].outputs = vec![stream("OUT 1-2", 2), stream("OUT 3-6", 4)];
        let devices = [controller("DDJ-FLX4", 4), card("UMC", 4, 4), headset, scarlett];
        let drawn = drawn(&Rig::default(), &devices);
        let called = |node: &str| -> Vec<_> {
            self::node(&drawn, node).ports.iter().map(|p| (p.jack, p.name.as_deref())).collect()
        };
        let jacks = [(Some(JackDto::Speakers), None), (Some(JackDto::Headphones), None)];
        assert_eq!(called("device:DDJ-FLX4:outputs"), jacks);
        assert_eq!(called("device:DDJ-FLX4:inputs")[3].0, Some(JackDto::Microphone));
        assert_eq!(called("device:UMC:outputs"), [(None, None), (None, None)]);
        assert_eq!(called("device:WH-1000XM4:outputs"), [(None, Some("Headphones"))]);
        assert_eq!(called("device:Scarlett:outputs"), [(None, Some("OUT 1-2")), (None, None), (None, None)]);
    }

    #[test]
    fn the_cables_are_those_of_the_dj_each_between_its_ports() {
        let devices = [controller("DDJ-FLX4", 4), of_the_computer("CABLE Input", 2, 0)];
        let rig = rig([
            (control("DDJ-FLX4", ControlPart::Deck { deck: 0 }), Sink::Deck { deck: 1 }),
            (control("DDJ-FLX4", ControlPart::Mixer), Sink::Mixer),
            (Source::Master, out("DDJ-FLX4", 0)),
            (Source::Headphones, out("DDJ-FLX4", 1)),
            (Source::Headphones, out("CABLE Input", 0)),
        ]);
        let drawn = drawn(&rig, &devices);
        let laid: Vec<_> = drawn.cables.iter().map(|c| (c.id.as_str(), c.kind)).collect();
        assert_eq!(
            laid,
            [
                ("control:DDJ-FLX4|deck0>prisme|input1", CableKindDto::Deck),
                ("control:DDJ-FLX4|mixer>prisme|mixer", CableKindDto::Control),
                ("prisme|master>device:DDJ-FLX4:outputs|0", CableKindDto::Master),
                ("prisme|headphones>device:DDJ-FLX4:outputs|2", CableKindDto::Headphones),
                ("prisme|headphones>device:CABLE Input:outputs|0", CableKindDto::Headphones),
            ]
        );
        assert!(drawn.heard && drawn.cables.iter().all(|c| !c.broken));
        assert_eq!(port(&drawn, "control:DDJ-FLX4|deck0").state, PortStateDto::Linked);
        assert_eq!(port(&drawn, "control:DDJ-FLX4|deck1").state, PortStateDto::Free);
    }

    #[test]
    fn a_port_lists_the_ports_a_cable_from_it_can_go_to() {
        let devices = [controller("DDJ-FLX4", 4), card("UMC", 0, 2)];
        let drawn = drawn(&Rig::default(), &devices);
        let outputs = ["device:DDJ-FLX4:outputs|0", "device:DDJ-FLX4:outputs|2"];
        for from in ["prisme|master", "prisme|headphones", "prisme|booth", "prisme|deck1"] {
            assert_eq!(port(&drawn, from).targets, outputs, "{from}");
        }
        let line = port(&drawn, "device:UMC:inputs|0");
        assert_eq!(
            line.targets,
            [
                "prisme|input0",
                "prisme|input1",
                "prisme|mic",
                "prisme|aux",
                "prisme|record",
                outputs[0],
                outputs[1],
            ]
        );
        assert_eq!(port(&drawn, "control:DDJ-FLX4|deck1").targets, ["prisme|input0", "prisme|input1"]);
        assert_eq!(port(&drawn, "control:DDJ-FLX4|mixer").targets, ["prisme|mixer"]);
        assert_eq!(port(&drawn, "prisme|mixer").targets, ["control:DDJ-FLX4|mixer"]);
    }

    #[test]
    fn a_cable_is_broken_where_it_plays_nowhere_and_the_others_to_the_same_device_are_not() {
        let devices = [card("Pair", 2, 0), card("Four", 4, 4)];
        let mut rig = rig([
            (Source::Master, out("Pair", 0)),
            (Source::Headphones, out("Four", 1)),
            (Source::Booth, out("Four", 4)),
        ]);
        rig.observe(&[card("Four", 10, 0)]);
        let wanted = plan(&rig, &devices, 2);
        let broken = |plan: &Plan, from: &str| {
            schematic(&rig, &devices, plan).cables.iter().find(|c| c.from == from).map(|c| c.broken)
        };
        assert_eq!(broken(&wanted, "prisme|master"), Some(false));
        assert_eq!(broken(&wanted, "prisme|headphones"), Some(false));
        let one = wanted.retaining(&[true], &[]);
        assert_eq!(broken(&one, "prisme|master"), Some(false));
        assert_eq!(broken(&one, "prisme|headphones"), Some(true), "the device is not opened");
    }

    #[test]
    fn a_device_away_is_a_ghost_with_the_ports_it_has_cables_on() {
        let mut rig = rig([
            (Source::Master, out("DDJ-FLX4", 0)),
            (Source::Headphones, out("DDJ-FLX4", 1)),
            (control("DDJ-FLX4", ControlPart::Deck { deck: 1 }), Sink::Deck { deck: 0 }),
            (Source::Booth, out("CABLE Input", 0)),
        ]);
        rig.observe(&[controller("DDJ-FLX4", 4), of_the_computer("CABLE Input", 2, 0)]);
        let drawn = drawn(&rig, &[of_the_computer("Speakers", 2, 0)]);
        let ghost = node(&drawn, "device:DDJ-FLX4:outputs");
        assert!(!ghost.present && ghost.icon == IconDto::Controller);
        let jacks: Vec<_> = ghost.ports.iter().map(|p| p.jack).collect();
        assert_eq!(jacks, [Some(JackDto::Speakers), Some(JackDto::Headphones)]);
        assert_eq!(ports(node(&drawn, "device:DDJ-FLX4:inputs")), ["deck1"]);
        let computer = node(&drawn, "computer:outputs");
        let states: Vec<_> = computer.ports.iter().map(|p| (p.name.as_deref(), p.state)).collect();
        let (free, broken) = (PortStateDto::Free, PortStateDto::Broken);
        assert_eq!(states, [(Some("Speakers"), free), (Some("CABLE Input"), broken)]);
        assert!(drawn.cables.len() == 4 && drawn.cables.iter().all(|c| c.broken));
        let absent: Vec<_> = drawn.problems.iter().map(Problem::device).map(DeviceKey::as_str).collect();
        assert_eq!(absent, ["DDJ-FLX4", "CABLE Input"]);
        assert!(ghost.ports.iter().all(|p| p.targets.is_empty()));
    }

    #[test]
    fn a_controller_that_is_not_open_drives_nothing() {
        let mut flx4 = controller("DDJ-FLX4", 4);
        flx4.controller.as_mut().unwrap().access = Access::Held;
        let rig = rig([(control("DDJ-FLX4", ControlPart::Mixer), Sink::Mixer)]);
        assert!(drawn(&rig, std::slice::from_ref(&flx4)).cables[0].broken);
        flx4.controller.as_mut().unwrap().access = Access::Unopened;
        assert!(!drawn(&rig, &[flx4]).cables[0].broken, "it is about to");
    }

    #[test]
    fn one_channel_of_a_pair_is_drawn_at_its_port_and_an_odd_channel_has_its_own() {
        let devices = [card("Desk", 0, 4), card("USB microphone", 0, 1)];
        let rig =
            rig([(input("Desk", Span::mono(3)), Sink::Mic), (input("Desk", Span::pair(0)), Sink::Record)]);
        let drawn = drawn(&rig, &devices);
        let laid: Vec<_> = drawn.cables.iter().map(|c| (c.id.as_str(), c.kind)).collect();
        assert_eq!(
            laid,
            [
                ("device:Desk:inputs|2>prisme|mic", CableKindDto::Live),
                ("device:Desk:inputs|0>prisme|record", CableKindDto::Record),
            ]
        );
        let alone = port(&drawn, "device:USB microphone:inputs|0");
        let takes = ["prisme|input0", "prisme|input1", "prisme|mic", "prisme|aux", "prisme|record"];
        assert_eq!(alone.targets, takes, "one channel goes where a pair does");
    }

    #[test]
    fn the_simulated_record_is_there_once_asked_for_or_cabled() {
        let shown =
            |rig: &Rig| drawn(rig, &[]).nodes.iter().any(|n| n.kind == NodeKindDto::Simulated && n.added);
        assert!(!shown(&Rig::default()));
        assert!(shown(&Rig { simulated: true, ..Rig::default() }));
        assert!(shown(&rig([(Source::Simulated, Sink::Deck { deck: 0 })])));
    }

    #[test]
    fn a_driver_of_no_card_is_the_djs_to_take_off() {
        let driver = Device { key: DeviceKey::new("asio:big"), ..card("Big", 2, 0) };
        let devices = [card("umc", 2, 0), driver];
        let mut rig = Rig::default();
        rig.observe(&devices);
        rig.set_driver(&devices[0].key, Some(Backend::Asio));
        rig.set_driver(&devices[1].key, Some(Backend::Asio));
        let added = |rig: &Rig| {
            let nodes = drawn(rig, &devices).nodes;
            nodes.into_iter().filter(|n| n.added).map(|n| n.name).collect::<Vec<_>>()
        };
        assert_eq!(added(&rig), ["Big"], "a card of the system stays, whatever its driver");
        rig.forget(&devices[1].key);
        assert!(added(&rig).is_empty());
    }
}

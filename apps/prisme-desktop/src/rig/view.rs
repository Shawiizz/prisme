//! The schematic the page draws, from the rig, the devices plugged in and the plan.

use crate::dto::{
    AddDto, CableDto, CableKindDto, ColumnDto, EndDto, IconDto, MeterDto, MixingDto, NodeDeviceDto, NodeDto,
    NodeKindDto, OfferDto, PortDto, PortStateDto, SchematicDto, SideDto,
};
use prisme_rig::{Cable, Context, Device, DeviceKey, Known, Plan, Rig, Shown, Sink, Source, Span};
use std::collections::BTreeSet;

const PRISME: &str = "prisme";
const SIMULATED: &str = "simulated";

fn outputs_node(key: &DeviceKey) -> String {
    format!("device:{key}:outputs")
}

fn inputs_node(key: &DeviceKey) -> String {
    format!("device:{key}:inputs")
}

fn control_node(key: &DeviceKey) -> String {
    format!("device:{key}:control")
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

/// One port being drawn, before the targets are known.
struct Built {
    node: usize,
    port: PortDto,
    flow: Flow,
}

enum Flow {
    Source(Source),
    Sink(Sink),
    Control,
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

/// The pairs of a device's channels there are cables on, whatever the device has: a device away
/// is drawn by them alone.
fn cabled_spans(rig: &Rig, key: &DeviceKey, output: bool) -> Vec<Span> {
    let mut spans: Vec<Span> = rig
        .cables
        .iter()
        .filter_map(|c| match (&c.from, &c.to, output) {
            (_, Sink::Output { device, span }, true) if device == key => Some(Span::pair(span.first / 2)),
            (Source::Input { device, span }, _, false) if device == key => Some(Span::pair(span.first / 2)),
            _ => None,
        })
        .collect();
    spans.sort();
    spans.dedup();
    spans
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

/// The schematic of `rig` on `devices`, `plan` its plan.
pub fn schematic(rig: &Rig, devices: &[Device], plan: &Plan, ctx: Context) -> SchematicDto {
    let mixing = mixing(rig, ctx.decks);
    let mut nodes: Vec<NodeDto> = Vec::new();
    let mut built: Vec<Built> = Vec::new();

    let mut add = |nodes: &mut Vec<NodeDto>, node: NodeDto, ports: Vec<(PortDto, Flow)>| {
        let at = nodes.len();
        nodes.push(NodeDto { ports: Vec::new(), ..node });
        for (port, flow) in ports {
            built.push(Built { node: at, port, flow });
        }
    };
    let port = |id: String, end: EndDto, state: PortStateDto, meter: Option<MeterDto>| PortDto {
        id,
        end,
        state,
        meter,
        targets: Vec::new(),
    };

    // Prisme
    let mut prisme: Vec<(PortDto, Flow)> = Vec::new();
    let show_decks = mixing != MixingDto::Software;
    let show_buses = mixing != MixingDto::External;
    let state_of = |source: &Source, sink: Option<&Sink>| {
        let cabled = rig.cables.iter().any(|c| c.from == *source && sink.is_none_or(|s| c.to == *s));
        let broken = rig
            .cables
            .iter()
            .any(|c| c.from == *source && sink.is_none_or(|s| c.to == *s) && is_broken(plan, c));
        match (cabled, broken) {
            (_, true) => PortStateDto::Broken,
            (true, false) => PortStateDto::Linked,
            _ => PortStateDto::Free,
        }
    };
    // the cables of a pair are drawn at its port, those that take one channel of it too
    let input_state = |key: &DeviceKey, at: Span| {
        let on: Vec<&Cable> = rig
            .cables
            .iter()
            .filter(|c| matches!(&c.from, Source::Input { device, span } if device == key && span.first / 2 == at.first / 2))
            .collect();
        match (on.is_empty(), on.iter().any(|c| is_broken(plan, c))) {
            (_, true) => PortStateDto::Broken,
            (false, false) => PortStateDto::Linked,
            _ => PortStateDto::Free,
        }
    };
    let sink_state = |sink: &Sink| {
        let cables: Vec<&Cable> = rig.cables.iter().filter(|c| c.to == *sink).collect();
        match (cables.is_empty(), cables.iter().any(|c| is_broken(plan, c))) {
            (_, true) => PortStateDto::Broken,
            (false, false) => PortStateDto::Linked,
            _ => PortStateDto::Free,
        }
    };
    let decks = 0..ctx.decks as u8;
    let live = [(Shown::Mic, Sink::Mic), (Shown::Aux, Sink::Aux), (Shown::Record, Sink::Record)];
    let live = live.into_iter().filter(|(item, _)| rig.shows(*item)).map(|(_, sink)| sink);
    for sink in decks.clone().map(|deck| Sink::Deck { deck }).chain(live) {
        prisme.push((
            port(sink_port(&sink), EndDto::Sink { sink: sink.clone() }, sink_state(&sink), None),
            Flow::Sink(sink),
        ));
    }
    let mut sources = Vec::new();
    if show_decks {
        sources.extend(decks.map(|deck| Source::Deck { deck }));
    }
    if show_buses {
        sources.push(Source::Master);
    }
    sources.push(Source::Headphones);
    if rig.shows(Shown::Booth) {
        sources.push(Source::Booth);
    }
    for source in sources {
        let id = source_port(&source);
        let state = state_of(&source, None);
        let meter = meter_of(&source);
        prisme
            .push((port(id, EndDto::Source { source: source.clone() }, state, meter), Flow::Source(source)));
    }
    let any_controller = devices.iter().any(|d| d.controller.is_some());
    if any_controller {
        prisme.push((
            port(format!("{PRISME}|control"), EndDto::Control, PortStateDto::Linked, None),
            Flow::Control,
        ));
    }
    add(
        &mut nodes,
        NodeDto {
            id: PRISME.into(),
            kind: NodeKindDto::Prisme,
            name: "Prisme".into(),
            icon: IconDto::Prisme,
            device: None,
            present: true,
            column: ColumnDto::Center,
            position: rig.layout.get(PRISME).copied(),
            ports: Vec::new(),
        },
        prisme,
    );

    // the simulated record
    if rig.shows(Shown::Simulated) {
        let source = Source::Simulated;
        let state = state_of(&source, None);
        let disc = port(source_port(&source), EndDto::Source { source: source.clone() }, state, None);
        add(
            &mut nodes,
            NodeDto {
                id: SIMULATED.into(),
                kind: NodeKindDto::Simulated,
                name: String::new(),
                icon: IconDto::Record,
                device: None,
                present: true,
                column: ColumnDto::Left,
                position: rig.layout.get(SIMULATED).copied(),
                ports: Vec::new(),
            },
            vec![(disc, Flow::Source(source))],
        );
    }

    // the devices there, then those away that have cables
    let mut absent: Vec<&Known> = rig.absent(devices).collect();
    absent.retain(|k| rig.uses(&k.key));
    for device in devices.iter().filter(|d| rig.sees(d)) {
        let driver = device.driver(rig.setup_of(&device.key).driver);
        let (outputs, inputs) = driver.map_or((0, 0), |d| (usize::from(d.outputs), usize::from(d.inputs)));
        let icon = if device.controller.is_some() {
            IconDto::Controller
        } else if device.is_default {
            IconDto::Computer
        } else {
            IconDto::Card
        };
        let node = |id: String, side: SideDto, column: ColumnDto| NodeDto {
            position: rig.layout.get(&id).copied(),
            id,
            kind: NodeKindDto::Device,
            name: device.name.clone(),
            icon,
            device: Some(NodeDeviceDto {
                key: device.key.clone(),
                side,
                controller: device.controller.clone(),
                is_default: device.is_default,
            }),
            present: true,
            column,
            ports: Vec::new(),
        };
        let control = |node: &str| {
            device.controller.as_ref().map(|_| {
                (port(format!("{node}|control"), EndDto::Control, PortStateDto::Linked, None), Flow::Control)
            })
        };
        if outputs > 0 {
            let id = outputs_node(&device.key);
            let mut ports: Vec<(PortDto, Flow)> = (0..outputs / 2)
                .map(|pair| {
                    let sink = Sink::Output { device: device.key.clone(), span: Span::pair(pair as u16) };
                    (
                        port(sink_port(&sink), EndDto::Sink { sink: sink.clone() }, sink_state(&sink), None),
                        Flow::Sink(sink),
                    )
                })
                .collect();
            ports.extend(control(&id));
            add(&mut nodes, node(id, SideDto::Outputs, ColumnDto::Right), ports);
        }
        if inputs > 0 {
            let id = inputs_node(&device.key);
            let ports = spans(inputs)
                .map(|span| {
                    let source = Source::Input { device: device.key.clone(), span };
                    let state = input_state(&device.key, span);
                    let id = source_port(&source);
                    (port(id, EndDto::Source { source: source.clone() }, state, None), Flow::Source(source))
                })
                .collect();
            add(&mut nodes, node(id, SideDto::Inputs, ColumnDto::Left), ports);
        }
        if outputs == 0 && inputs == 0 {
            let id = control_node(&device.key);
            let ports = control(&id).into_iter().collect();
            add(&mut nodes, node(id, SideDto::Control, ColumnDto::Right), ports);
        }
    }
    for known in absent {
        let sides =
            [(true, cabled_spans(rig, &known.key, true)), (false, cabled_spans(rig, &known.key, false))];
        for (output, spans) in sides.into_iter().filter(|(_, spans)| !spans.is_empty()) {
            let id = if output { outputs_node(&known.key) } else { inputs_node(&known.key) };
            let ports = spans
                .into_iter()
                .map(|span| {
                    if output {
                        let sink = Sink::Output { device: known.key.clone(), span };
                        (
                            port(
                                sink_port(&sink),
                                EndDto::Sink { sink: sink.clone() },
                                PortStateDto::Broken,
                                None,
                            ),
                            Flow::Sink(sink),
                        )
                    } else {
                        let source = Source::Input { device: known.key.clone(), span };
                        (
                            port(
                                source_port(&source),
                                EndDto::Source { source: source.clone() },
                                PortStateDto::Broken,
                                None,
                            ),
                            Flow::Source(source),
                        )
                    }
                })
                .collect();
            let node = NodeDto {
                position: rig.layout.get(&id).copied(),
                id,
                kind: NodeKindDto::Device,
                name: known.name.clone(),
                icon: IconDto::Card,
                device: Some(NodeDeviceDto {
                    key: known.key.clone(),
                    side: if output { SideDto::Outputs } else { SideDto::Inputs },
                    controller: None,
                    is_default: false,
                }),
                present: false,
                column: if output { ColumnDto::Right } else { ColumnDto::Left },
                ports: Vec::new(),
            };
            add(&mut nodes, node, ports);
        }
    }

    // the targets of each port: the ports a cable from it can go to
    let ends: Vec<(usize, &Flow)> = built.iter().enumerate().map(|(i, b)| (i, &b.flow)).collect();
    let present = |node: usize| nodes[node].present;
    let targets: Vec<Vec<String>> = built
        .iter()
        .map(|b| {
            if !present(b.node) {
                return Vec::new();
            }
            ends.iter()
                .filter(|(i, _)| present(built[*i].node))
                .filter(|(_, other)| match (&b.flow, other) {
                    (Flow::Source(from), Flow::Sink(to)) | (Flow::Sink(to), Flow::Source(from)) => {
                        Cable { from: from.clone(), to: to.clone() }.is_valid(ctx.decks)
                    }
                    _ => false,
                })
                .map(|(i, _)| built[*i].port.id.clone())
                .collect()
        })
        .collect();
    for (b, targets) in built.iter_mut().zip(targets) {
        b.port.targets = targets;
    }
    for b in built {
        nodes[b.node].ports.push(b.port);
    }

    // the cables, those with both their ends on the page
    let port_ids: BTreeSet<&str> = nodes.iter().flat_map(|n| n.ports.iter().map(|p| p.id.as_str())).collect();
    let mut cables: Vec<CableDto> = rig
        .cables
        .iter()
        .filter_map(|cable| {
            let (from, to) = (source_port(&cable.from), sink_port(&cable.to));
            (port_ids.contains(from.as_str()) && port_ids.contains(to.as_str())).then(|| CableDto {
                id: format!("{from}>{to}"),
                broken: is_broken(plan, cable),
                kind: kind_of(cable),
                cable: Some(cable.clone()),
                from,
                to,
            })
        })
        .collect();
    let control_ports =
        |node: &NodeDto| node.ports.iter().find(|p| p.end == EndDto::Control).map(|p| p.id.clone());
    if let Some(hub) = nodes.iter().find(|n| n.id == PRISME).and_then(control_ports) {
        for node in nodes.iter().filter(|n| n.id != PRISME) {
            if let Some(end) = control_ports(node) {
                cables.push(CableDto {
                    id: format!("{hub}>{end}"),
                    from: hub.clone(),
                    to: end,
                    kind: CableKindDto::Control,
                    broken: false,
                    cable: None,
                });
            }
        }
    }

    // each column in the order of what its cables join on Prisme, so that they cross less
    let row = |port: &str| nodes[0].ports.iter().position(|p| p.id == port);
    let rows: Vec<Option<usize>> = nodes
        .iter()
        .map(|node| {
            let on = |end: &str| node.ports.iter().any(|p| p.id == end);
            let joined = cables.iter().filter(|c| c.kind != CableKindDto::Control);
            joined
                .filter_map(|c| match (on(&c.from), on(&c.to)) {
                    (true, false) => row(&c.to),
                    (false, true) => row(&c.from),
                    _ => None,
                })
                .min()
        })
        .collect();
    let mut order: Vec<usize> = (1..nodes.len()).collect();
    order.sort_by_key(|&n| (rows[n].is_none(), rows[n]));
    let mut nodes: Vec<Option<NodeDto>> = nodes.into_iter().map(Some).collect();
    let nodes = std::iter::once(0).chain(order).filter_map(|n| nodes[n].take()).collect();

    let add_menu = [Shown::Booth, Shown::Mic, Shown::Aux, Shown::Record, Shown::Simulated]
        .map(|item| AddDto { item, added: rig.shows(item) })
        .to_vec();
    let others =
        devices.iter().filter(|d| !rig.sees(d) && !d.drivers.is_empty()).map(Device::known).collect();
    SchematicDto {
        nodes,
        cables,
        add: add_menu,
        others,
        problems: plan.problems.clone(),
        mixing,
        decks: ctx.decks,
        offers: rig
            .offers(devices, ctx)
            .into_iter()
            .map(|(device, part)| OfferDto { key: device.key.clone(), name: device.name.clone(), part })
            .collect(),
    }
}

/// Forgets where the nodes of `device` were put.
pub fn forget_places(rig: &mut Rig, device: &DeviceKey) {
    for node in [outputs_node(device), inputs_node(device), control_node(device)] {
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
    use prisme_rig::{plan, Controller, Driver, Handle, Part};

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
            is_default: false,
            built_in: false,
        }
    }

    fn controller(name: &str, outputs: u16) -> Device {
        let (port, model) = (name.into(), name.into());
        let controller = Controller { port, model, mixes_in_software: true, mixes_headphones: false };
        Device { controller: Some(controller), ..card(name, outputs, 0) }
    }

    fn drawn(rig: &Rig, devices: &[Device]) -> SchematicDto {
        schematic(rig, devices, &plan(rig, devices, TWO), TWO)
    }

    fn node<'a>(schematic: &'a SchematicDto, id: &str) -> &'a NodeDto {
        schematic.nodes.iter().find(|n| n.id == id).unwrap_or_else(|| panic!("no node {id}"))
    }

    fn cable<'a>(schematic: &'a SchematicDto, from: &str, to: &str) -> &'a CableDto {
        schematic
            .cables
            .iter()
            .find(|c| c.from == from && c.to == to)
            .unwrap_or_else(|| panic!("no cable {from} to {to}"))
    }

    #[test]
    fn a_controller_and_its_card_are_one_card_with_the_master_and_the_headphones_cabled() {
        let devices = [controller("DDJ-FLX4", 4)];
        let mut rig = Rig::default();
        rig.autowire(&devices, TWO);
        let drawn = drawn(&rig, &devices);
        assert_eq!(
            drawn.nodes.iter().map(|n| n.id.as_str()).collect::<Vec<_>>(),
            ["prisme", "device:DDJ-FLX4:outputs"]
        );
        assert_eq!(drawn.mixing, MixingDto::Software);
        let card = node(&drawn, "device:DDJ-FLX4:outputs");
        assert!(card.present && card.column == ColumnDto::Right);
        assert_eq!(
            card.ports.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(),
            [
                "device:DDJ-FLX4:outputs|pair0",
                "device:DDJ-FLX4:outputs|pair1",
                "device:DDJ-FLX4:outputs|control",
            ]
        );
        assert_eq!(
            cable(&drawn, "prisme|master", "device:DDJ-FLX4:outputs|pair0").kind,
            CableKindDto::Master
        );
        assert_eq!(
            cable(&drawn, "prisme|headphones", "device:DDJ-FLX4:outputs|pair1").kind,
            CableKindDto::Headphones
        );
        assert_eq!(
            cable(&drawn, "prisme|control", "device:DDJ-FLX4:outputs|control").kind,
            CableKindDto::Control
        );
        assert!(drawn.cables.iter().all(|c| !c.broken) && drawn.problems.is_empty());
    }

    #[test]
    fn the_dj_is_asked_about_a_device_made_for_djs_and_told_what_it_would_do() {
        let speakers = card("Speakers", 2, 0);
        let mut rig = Rig::default();
        rig.autowire(std::slice::from_ref(&speakers), TWO);
        let devices = [speakers, controller("DDJ-FLX4", 4), card("UMC", 4, 4)];
        let offers =
            |rig: &Rig| drawn(rig, &devices).offers.into_iter().map(|o| (o.name, o.part)).collect::<Vec<_>>();
        assert_eq!(offers(&rig), [("DDJ-FLX4".into(), Part::Sound), ("UMC".into(), Part::Sound)]);
        rig.autowire(&devices, TWO);
        assert_eq!(offers(&rig), [("UMC".into(), Part::Inputs)], "the controller mixes");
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
        assert_eq!(drawn.mixing, MixingDto::External);
        let ids: Vec<&str> = node(&drawn, "prisme").ports.iter().map(|p| p.id.as_str()).collect();
        assert_eq!(
            ids,
            ["prisme|input0", "prisme|input1", "prisme|deck0", "prisme|deck1", "prisme|headphones"]
        );
        assert_eq!(cable(&drawn, "prisme|deck1", "device:UMC:outputs|pair1").kind, CableKindDto::Deck);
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
        assert_eq!(names, ["Prisme", "C", "B", "A"], "the controller nothing plays on comes last");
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

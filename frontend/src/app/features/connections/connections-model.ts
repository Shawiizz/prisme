import { t } from '../../core/i18n/i18n';
import { PHONE } from '../../core/platform';
import { offerText } from '../../core/services/rig.service';
import { deckLetter } from '../../shared/time';
import type {
  CableKind,
  CableSink,
  CableSource,
  ChannelSpan,
  ControllerPart,
  DeviceKey,
  Jack,
  LiveSource,
  NodeColumn,
  NodeIcon,
  NodeKind,
  NodePosition,
  PortEnd,
  PortMeter,
  PortState,
  RigCable,
  RigController,
  RigProblem,
  Schematic,
  SchematicItem,
  SchematicNode,
  SchematicPort,
  SignalState,
} from '../../core/models/backend';

/** Where a port's dot sits on its node: what leaves is on the right, what arrives on the left. */
export type Side = 'left' | 'right';

/** A port, as the page draws it. */
export interface PortView {
  id: string;
  flow: PortEnd['flow'];
  side: Side;
  label: string;
  /** What plays or takes there, said on a card's port. */
  tag: string | null;
  state: PortState;
  /** What its cable carries: the colour of its dot. */
  kind: CableKind | null;
  /** What a cable on it carries, whether it has one or not, where that is told. */
  carries: CableKind | null;
  meter: PortMeter | null;
  /** The deck it is of: what comes into it, or where it plays. */
  deck: number | null;
  /** The live source of the mixer it brings something into. */
  live: LiveSource | null;
  /** The ports a cable from this one can go to. */
  targets: readonly string[];
  /** Joined by Prisme itself: no cable of the DJ's goes there. */
  fixed: boolean;
  /** What a screen reader reads. */
  description: string;
}

/** A node, as the page draws it. */
export interface NodeView {
  id: string;
  kind: NodeKind;
  column: NodeColumn;
  title: string;
  subtitle: string | null;
  /** What its device is, whichever side of it this is. */
  about: string | null;
  icon: NodeIcon | 'phone';
  /** Unplugged, kept for its cables. */
  ghost: boolean;
  device: DeviceKey | null;
  controller: RigController | null;
  /** Where the DJ put it, if they did. */
  position: NodePosition | null;
  /** Its ports, by the edge their dots are on. */
  left: readonly PortView[];
  right: readonly PortView[];
}

export interface CableView {
  id: string;
  from: string;
  to: string;
  kind: CableKind;
  broken: boolean;
  /** What is sent back to cut it; none for what a controller drives. */
  cable: RigCable | null;
}

/** How the schematic stands, in a few words. */
export interface Status {
  ok: boolean;
  text: string;
}

/** One line of the menu that adds to the schematic. */
export type AddEntry =
  | {
      kind: 'item';
      item: SchematicItem;
      label: string;
      note: string;
      /** It is on the schematic: chosen again, it comes off. */
      added: boolean;
    }
  | { kind: 'device'; device: DeviceKey; label: string; note: string };

export interface ConnectionsView {
  nodes: readonly NodeView[];
  cables: readonly CableView[];
  menu: readonly AddEntry[];
  status: Status;
}

/** What the signal of a record is, as a mark (`.pr-sig`) and in words. */
export const SIGNALS: Record<SignalState, { mark: string; label: () => string }> = {
  ok: { mark: 'pr-sig--ok', label: () => t('locked') },
  bounce: { mark: 'pr-sig--weak', label: () => t('unsteady') },
  none: { mark: 'pr-sig--none', label: () => t('none') },
};

const JACKS: Record<Jack, () => string> = {
  speakers: () => t('Speakers'),
  headphones: () => t('Headphones'),
  computer: () => t('Speakers or headphones'),
};

const PARTS: Record<ControllerPart, () => string> = {
  left: () => t('Left side'),
  centre: () => t('Faders and knobs'),
  right: () => t('Right side'),
  whole: () => t('Controls'),
};

const COLUMNS: Record<NodeColumn, number> = { left: 0, center: 1, right: 2 };

/** The numbers of the channels of a span, as a card prints them: the first from 1. */
function numbered({ first }: ChannelSpan): { a: number; b: number } {
  return { a: first + 1, b: first + 2 };
}

function sourceLabel(source: CableSource): string {
  switch (source.kind) {
    case 'master':
      return t('Master');
    case 'headphones':
      return t('Headphones');
    case 'booth':
      return t('Booth');
    case 'deck':
      return t('Deck {deck}', { deck: deckLetter(source.deck) });
    case 'simulated':
      return t('Record');
    case 'input': {
      const { a, b } = numbered(source.span);
      return source.span.stereo ? t('Inputs {a}-{b}', { a, b }) : t('Input {n}', { n: a });
    }
  }
}

function sinkLabel(sink: CableSink): string {
  switch (sink.kind) {
    case 'output': {
      const { a, b } = numbered(sink.span);
      return sink.span.stereo ? t('Outputs {a}-{b}', { a, b }) : t('Output {n}', { n: a });
    }
    case 'deck':
    case 'mixer':
      return t('Deck {deck}', { deck: deckLetter(sink.deck) });
    case 'mic':
      return t('Microphone');
    case 'aux':
      return t('Aux line');
    case 'record':
      return t('Recording');
  }
}

/** The deck a port is of, if it is of one. */
function deckOf(end: PortEnd): number | null {
  if (end.flow === 'source') return end.source.kind === 'deck' ? end.source.deck : null;
  if (end.flow === 'sink') {
    return end.sink.kind === 'deck' || end.sink.kind === 'mixer' ? end.sink.deck : null;
  }
  return null;
}

/** The live source a port brings something into, if it is of one. */
function liveOf(end: PortEnd): LiveSource | null {
  if (end.flow !== 'sink') return null;
  return end.sink.kind === 'mic' || end.sink.kind === 'aux' ? end.sink.kind : null;
}

/** What a cable on `end` carries, where that does not depend on the other end. */
function carriesOf(end: PortEnd): CableKind | null {
  if (end.flow === 'control' || end.flow === 'mixer') return null;
  if (end.flow === 'source') {
    switch (end.source.kind) {
      case 'master':
        return 'master';
      case 'headphones':
        return 'headphones';
      case 'booth':
        return 'booth';
      case 'deck':
      case 'simulated':
        return 'deck';
      case 'input':
        return null;
    }
  }
  switch (end.sink.kind) {
    case 'deck':
    case 'mixer':
      return 'deck';
    case 'mic':
    case 'aux':
      return 'live';
    case 'record':
      return 'record';
    case 'output':
      return null;
  }
}

/** The name of a port: what is plugged there, else what plays or takes there. */
export function portLabel({ end, jack }: SchematicPort): string {
  if (jack) return JACKS[jack]();
  switch (end.flow) {
    case 'source':
      return sourceLabel(end.source);
    case 'sink':
      return sinkLabel(end.sink);
    case 'control':
      return PARTS[end.part]();
    case 'mixer':
      return t('Mixing');
  }
}

export function nodeTitle(node: SchematicNode): string {
  if (node.kind === 'simulated') return t('Simulated record');
  if (node.device?.computer) return PHONE ? t('This device') : t('Computer');
  return node.name;
}

/** What a card of inputs or of outputs is called, plugged in or not. */
const CARDS = {
  inputs: {
    here: () => t('Sound card · inputs'),
    away: () => t('Sound card · inputs · unplugged'),
  },
  outputs: {
    here: () => t('Sound card · outputs'),
    away: () => t('Sound card · outputs · unplugged'),
  },
};

/** What the device of a node is, as its settings say it. */
export function deviceSubtitle(schematic: Schematic, { device, name, present }: SchematicNode) {
  if (device?.computer) return name || null;
  if (device?.controller) {
    const sounds = schematic.nodes.some(
      (n) => n.device?.key === device.key && n.device.side === 'outputs',
    );
    return sounds ? t('Controller and sound card') : t('Controller');
  }
  return present ? t('Sound card') : t('Sound card · unplugged');
}

/** What a node says under its name: which side of its device it is; of the computer, what plays
 * its sound where that is not its own card. */
export function nodeSubtitle({ kind, device, name, present }: SchematicNode): string | null {
  if (kind === 'simulated') return t('To try');
  if (!device) return null;
  if (device.computer) return name || null;
  if (device.controller) return device.side === 'inputs' ? t('Controller') : t('Sound card');
  const card = CARDS[device.side];
  return present ? card.here() : card.away();
}

/** Who may mix, as the DJ is asked: Prisme, driven by the controller plugged in whose faders are
 * for it, if one is; or a mixer of theirs. */
export function mixers({ nodes }: Schematic): Record<'software' | 'external', string> {
  const controllers = nodes.flatMap((n) => n.device?.controller ?? []);
  const mixing = controllers.find((c) => c.open && c.mixesInSoftware);
  return { software: mixing?.model ?? 'Prisme', external: t('Hardware mixer') };
}

/** The ports of `schematic` by their ids, each with its node. */
export function portIndex(
  schematic: Schematic,
): ReadonlyMap<string, { node: SchematicNode; port: SchematicPort }> {
  return new Map(
    schematic.nodes.flatMap((node) => node.ports.map((port) => [port.id, { node, port }] as const)),
  );
}

const STATE_WORDS: Record<PortState, () => string> = {
  free: () => t('free'),
  linked: () => t('cabled'),
  broken: () => t('device away'),
};

/** The view of `schematic`: the nodes from the left to the right, with what each port says. */
export function buildView(schematic: Schematic): ConnectionsView {
  const index = portIndex(schematic);
  const labels = new Map([...index].map(([id, { port }]) => [id, portLabel(port)] as const));
  const cablesOn = (id: string) => schematic.cables.filter((c) => c.from === id || c.to === id);

  const portView = (node: SchematicNode, port: SchematicPort): PortView => {
    const on = cablesOn(port.id);
    const first = on.at(0);
    const { flow } = port.end;
    const label = labels.get(port.id) ?? '';
    // a device's port says what is at the other end, unless that has its very name, and shows
    // the level of what plays on it
    const carried =
      node.kind === 'prisme'
        ? []
        : on.map((c) => labels.get(c.from === port.id ? c.to : c.from) ?? '');
    const feeding = flow === 'sink' && first ? index.get(first.from)?.port.meter : null;
    return {
      id: port.id,
      flow,
      side: flow === 'source' || flow === 'control' ? 'right' : 'left',
      label,
      tag: carried.filter((name) => name !== label).join(' · ') || null,
      state: port.state,
      kind: first?.kind ?? null,
      carries: carriesOf(port.end),
      meter: port.meter ?? feeding ?? null,
      deck: deckOf(port.end),
      live: liveOf(port.end),
      targets: port.targets,
      fixed: flow === 'control' || flow === 'mixer',
      description: t('{node}: {port}, {state}', {
        node: nodeTitle(node),
        port: label,
        state: STATE_WORDS[port.state](),
      }),
    };
  };

  const nodes = [...schematic.nodes]
    .sort((a, b) => COLUMNS[a.column] - COLUMNS[b.column])
    .map((node): NodeView => {
      const ports = node.ports.map((port) => portView(node, port));
      return {
        id: node.id,
        kind: node.kind,
        column: node.column,
        title: nodeTitle(node),
        subtitle: nodeSubtitle(node),
        about: node.device ? deviceSubtitle(schematic, node) : null,
        icon: PHONE && node.icon === 'computer' ? 'phone' : node.icon,
        ghost: !node.present,
        device: node.device?.key ?? null,
        controller: node.device?.controller ?? null,
        position: node.position,
        left: ports.filter((p) => p.side === 'left'),
        right: ports.filter((p) => p.side === 'right'),
      };
    });

  return {
    nodes,
    cables: schematic.cables.map(({ id, from, to, kind, broken, cable }) => ({
      id,
      from,
      to,
      kind,
      broken,
      cable,
    })),
    menu: addMenu(schematic),
    status: statusOf(schematic),
  };
}

/** What is wrong with a device, by the name it has on the page. */
function problemText({ kind, device, name: known }: RigProblem, nodes: Schematic['nodes']): string {
  const drawn = nodes.find((n) => n.device?.key === device);
  const name = drawn ? nodeTitle(drawn) : known;
  switch (kind) {
    case 'absent':
      return t('{name} is unplugged', { name });
    case 'beyond':
      return t('{name} has fewer channels than its cables ask', { name });
    case 'unused':
      return t('{name} is not used: its driver does not run beside the other cards', { name });
  }
}

/** How the schematic stands: the first thing wrong, with how many more there are; else the
 * device the DJ is asked about; else that all is cabled. */
export function statusOf({ nodes, problems, offers }: Schematic): Status {
  const wrong = problems.filter(
    (p, i) => problems.findIndex((q) => q.kind === p.kind && q.device === p.device) === i,
  );
  if (wrong.length > 0) {
    const first = problemText(wrong[0], nodes);
    const more = wrong.length - 1;
    return { ok: false, text: more > 0 ? t('{first} and {n} more', { first, n: more }) : first };
  }
  if (offers.length > 0) return { ok: false, text: offerText(offers[0]) };
  return { ok: true, text: t('Everything is cabled') };
}

const ITEMS: Record<SchematicItem, { label: () => string; note: () => string }> = {
  headphones: { label: () => t('Headphones'), note: () => t('output') },
  booth: { label: () => t('Booth'), note: () => t('output') },
  mic: { label: () => t('Microphone'), note: () => t('input') },
  aux: { label: () => t('Aux line'), note: () => t('input') },
  record: { label: () => t('Recording'), note: () => t('input') },
  simulated: { label: () => t('Simulated record'), note: () => t('to try') },
};

/** What "Add" offers: the devices plugged in that nothing is cabled to, the items of the
 * schematic. */
export function addMenu({ add, others }: Schematic): AddEntry[] {
  const devices = others.map((d): AddEntry => ({
    kind: 'device',
    device: d.key,
    label: d.name,
    note: t('plugged in'),
  }));
  const items = add.map(({ item, added }): AddEntry => {
    const { label, note } = ITEMS[item];
    return { kind: 'item', item, label: label(), note: note(), added };
  });
  return [...devices, ...items];
}

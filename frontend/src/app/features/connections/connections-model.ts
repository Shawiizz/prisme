import { t } from '../../core/i18n/i18n';
import { offerText } from '../../core/services/rig.service';
import { deckLetter } from '../../shared/time';
import type {
  CableKind,
  CableSink,
  CableSource,
  ChannelSpan,
  DeviceKey,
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

/** Where a port's dot sits on its node: a source's cables leave on the right, a sink's arrive
 * on the left. */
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
  /** How many cables are on it, the control cable aside. */
  cables: number;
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
  icon: NodeIcon;
  /** Unplugged, kept for its cables. */
  ghost: boolean;
  device: DeviceKey | null;
  controller: RigController | null;
  /** Where the DJ put it, if they did. */
  position: NodePosition | null;
  /** What takes cables, on the left. */
  sinks: readonly PortView[];
  /** What cables leave from, on the right. */
  sources: readonly PortView[];
  /** The control port, joined by Prisme itself. */
  control: PortView | null;
}

export interface CableView {
  id: string;
  from: string;
  to: string;
  kind: CableKind;
  broken: boolean;
  /** What is sent back to cut it; none for a control cable. */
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
  if (end.flow === 'control') return 'control';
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

/** The name of a port: what plays or takes there. */
export function portLabel(node: SchematicNode, port: SchematicPort): string {
  const end = port.end;
  if (end.flow === 'source') return sourceLabel(end.source);
  if (end.flow === 'sink') return sinkLabel(end.sink);
  return node.kind === 'prisme'
    ? t('Controllers')
    : (node.device?.controller?.model ?? t('Controller'));
}

export function nodeTitle(node: SchematicNode): string {
  return node.kind === 'simulated' ? t('Simulated record') : node.name;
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

/** What a device is, as its settings say it. */
export function deviceSubtitle(node: SchematicNode): string {
  const device = node.device;
  if (device?.controller) {
    return device.side === 'control' ? t('Controller') : t('Controller and sound card');
  }
  if (device?.isDefault) return t('Computer · default output');
  return node.present ? t('Sound card') : t('Sound card · unplugged');
}

/** What a device node says under its name: what the device is, and which side of it this is. */
export function nodeSubtitle(node: SchematicNode): string | null {
  if (node.kind === 'prisme') return null;
  if (node.kind === 'simulated') return t('To try');
  const device = node.device;
  if (device && !device.controller && !device.isDefault && device.side !== 'control') {
    const card = CARDS[device.side];
    return node.present ? card.here() : card.away();
  }
  return deviceSubtitle(node);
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
  const labels = new Map(
    [...index].map(([id, { node, port }]) => [id, portLabel(node, port)] as const),
  );
  const cablesOn = (id: string) =>
    schematic.cables.filter((c) => c.kind !== 'control' && (c.from === id || c.to === id));

  const portView = (node: SchematicNode, port: SchematicPort): PortView => {
    const on = cablesOn(port.id);
    const first = on.at(0);
    const { flow } = port.end;
    const prisme = node.kind === 'prisme';
    // a card's port says what plays on it, and shows the level of that
    const carried = prisme
      ? []
      : on.map((c) => labels.get(c.from === port.id ? c.to : c.from) ?? '');
    const feeding = flow === 'sink' && first ? index.get(first.from)?.port.meter : null;
    const label = labels.get(port.id) ?? '';
    return {
      id: port.id,
      flow,
      side: flow === 'source' || (flow === 'control' && prisme) ? 'right' : 'left',
      label,
      tag: carried.length > 0 ? carried.join(' · ') : null,
      state: port.state,
      kind: first?.kind ?? null,
      carries: carriesOf(port.end),
      meter: port.meter ?? feeding ?? null,
      deck: deckOf(port.end),
      live: liveOf(port.end),
      targets: port.targets,
      cables: on.length,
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
        about: node.device ? deviceSubtitle(node) : null,
        icon: node.icon,
        ghost: !node.present,
        device: node.device?.key ?? null,
        controller: node.device?.controller ?? null,
        position: node.position,
        sinks: ports.filter((p) => p.flow === 'sink'),
        sources: ports.filter((p) => p.flow === 'source'),
        control: ports.find((p) => p.flow === 'control') ?? null,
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

function problemText({ kind, name }: RigProblem): string {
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
export function statusOf({ problems, offers }: Schematic): Status {
  const wrong = problems.filter(
    (p, i) => problems.findIndex((q) => q.kind === p.kind && q.device === p.device) === i,
  );
  if (wrong.length > 0) {
    const first = problemText(wrong[0]);
    const more = wrong.length - 1;
    return { ok: false, text: more > 0 ? t('{first} and {n} more', { first, n: more }) : first };
  }
  if (offers.length > 0) return { ok: false, text: offerText(offers[0]) };
  return { ok: true, text: t('Everything is cabled') };
}

const ITEMS: Record<SchematicItem, { label: () => string; note: () => string }> = {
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

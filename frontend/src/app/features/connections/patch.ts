import { t } from '../../core/i18n/i18n';
import { PHONE } from '../../core/platform';
import { deckLetter } from '../../shared/time';
import type {
  CableKind,
  CableSink,
  CableSource,
  ChannelSpan,
  DeviceKey,
  Jack,
  LiveSource,
  NodeColumn,
  NodeIcon,
  NodeKind,
  NodePosition,
  PortMeter,
  PortState,
  RigCable,
  RigController,
  RigProblem,
  Schematic,
  SchematicNode,
  SchematicPort,
} from '../../core/models/backend';

/** What the side drawer shows the settings of. */
export type Drawer =
  | { kind: 'device'; device: DeviceKey }
  | { kind: 'mixer' }
  | { kind: 'deck'; deck: number }
  | { kind: 'live'; source: LiveSource };

export interface PortView {
  id: string;
  /** A source is on the right edge of its node, a sink on the left one. */
  flow: 'source' | 'sink';
  title: string;
  /** What tells it from the others by its name: its channels, its card. */
  note: string | null;
  state: PortState;
  /** What the cable on it carries, if one is; else what one would, if that is known. */
  kind: CableKind | null;
  meter: PortMeter | null;
  /** What a press on its name shows. */
  opens: Drawer | null;
  /** The deck of Prisme it is of. */
  deck: number | null;
  targets: readonly string[];
  /** What it is for, where Prisme says it: a port of its own. */
  about: string | null;
  description: string;
}

export interface NodeView {
  id: string;
  kind: NodeKind;
  column: NodeColumn;
  title: string;
  note: string | null;
  /** What `note` says is wrong. */
  wrong: boolean;
  icon: NodeIcon | 'phone';
  /** Unplugged, kept for its cables. */
  ghost: boolean;
  /** The DJ added it: theirs to take off. */
  added: boolean;
  /** A controller that has not all its usual cables, which can be laid at once. */
  cables: boolean;
  device: DeviceKey | null;
  opens: Drawer | null;
  position: NodePosition | null;
  /** Its ports, by the edge their dots are on. */
  sinks: readonly PortView[];
  sources: readonly PortView[];
}

export interface CableView {
  id: string;
  from: string;
  to: string;
  kind: CableKind;
  broken: boolean;
  cable: RigCable;
  name: string;
}

export interface Status {
  ok: boolean;
  text: string;
}

const JACKS: Record<Jack, () => string> = {
  speakers: () => t('Speakers'),
  headphones: () => t('Headphones'),
  microphone: () => t('Microphone'),
  phone: () => t('Speaker or headphones'),
};

/** The channels of a span, as a card prints them: the first is 1. */
const numbers = ({ first }: ChannelSpan) => ({ a: first + 1, b: first + 2 });

function inputs(span: ChannelSpan): string {
  const { a, b } = numbers(span);
  return span.stereo ? t('Inputs {a}-{b}', { a, b }) : t('Input {a}', { a });
}

function outputs(span: ChannelSpan): string {
  const { a, b } = numbers(span);
  return span.stereo ? t('Outputs {a}-{b}', { a, b }) : t('Output {a}', { a });
}

interface Named {
  title: string;
  note?: string | null;
}

/** Channels of a device: by what is plugged there, else by the name the system has for them, else
 * by their numbers. */
function channels(numbered: string, { jack, name, card }: SchematicPort): Named {
  if (jack) return { title: JACKS[jack](), note: jack === 'phone' ? null : numbered };
  return name ? { title: name, note: card } : { title: numbered };
}

/** A part of `controller`: what its deck `deck` is on it, where it has one either side. */
function part(deck: number, controller: RigController | null): Named {
  const number = t('Deck {deck}', { deck: deck + 1 });
  if (!controller?.twoSides) return { title: number };
  const title = deck % 2 === 0 ? t('Left side') : t('Right side');
  return { title, note: controller.decks.length > 2 ? number : null };
}

function sourceName(source: CableSource, port: SchematicPort, node: SchematicNode): Named {
  switch (source.kind) {
    case 'deck':
      return { title: t('Deck {deck} alone', { deck: deckLetter(source.deck) }) };
    case 'master':
      return { title: t('Master') };
    case 'headphones':
      return { title: t('Headphones') };
    case 'booth':
      return { title: t('Booth') };
    case 'simulated':
      return { title: t('Its signal') };
    case 'input':
      return channels(inputs(source.span), port);
    case 'control': {
      const controller = node.device?.controller ?? null;
      if (source.part.kind === 'deck') return part(source.part.deck, controller);
      return { title: controller?.mixesInSoftware ? t('Faders and knobs') : t('Other keys') };
    }
  }
}

function sinkName(sink: CableSink, port: SchematicPort): Named {
  switch (sink.kind) {
    case 'output':
      return channels(outputs(sink.span), port);
    case 'deck':
      return { title: t('Deck {deck}', { deck: deckLetter(sink.deck) }) };
    case 'mixer':
      return { title: t('Mixing') };
    case 'mic':
      return { title: t('Microphone') };
    case 'aux':
      return { title: t('Aux line') };
    case 'record':
      return { title: t('Recording') };
  }
}

/** What a port of Prisme is for. */
function about({ end }: SchematicPort): string | null {
  switch (end.flow === 'source' ? end.source.kind : end.sink.kind) {
    case 'deck':
      return end.flow === 'source'
        ? t('The deck alone, for a channel of your own mixer')
        : t("What drives the deck: a side of a controller, or a turntable's input");
    case 'master':
      return t('What the audience hears: the speakers of the room');
    case 'headphones':
      return t('For your ears only: the decks on CUE and the tracks previewed');
    case 'booth':
      return t('The master at a volume of its own, for the speakers beside you');
    case 'mixer':
      return t("The faders and knobs that move Prisme's mixer");
    case 'mic':
      return t('Your microphone, in the mix');
    case 'aux':
      return t('Another source in the mix: a phone, a CD player');
    case 'record':
      return t('What is recorded: the master, or the input of your own mixer');
    default:
      return null;
  }
}

export function portName(port: SchematicPort, node: SchematicNode): Named {
  const { end } = port;
  return end.flow === 'source' ? sourceName(end.source, port, node) : sinkName(end.sink, port);
}

export function nodeTitle(node: SchematicNode): string {
  switch (node.kind) {
    case 'computer':
      return PHONE ? t('This device') : t('Computer');
    case 'simulated':
      return t('Simulated record');
    default:
      return node.name;
  }
}

/** How many channels the ports of a card are. */
function channelCount(node: SchematicNode): number {
  const spans = node.ports.flatMap(({ end }) => {
    if (end.flow === 'source') return end.source.kind === 'input' ? [end.source.span] : [];
    return end.sink.kind === 'output' ? [end.sink.span] : [];
  });
  return spans.reduce((sum, span) => sum + (span.stereo ? 2 : 1), 0);
}

/** Who mixes, as the cables say it, once something is heard. */
function whoMixes({ heard, mixedOutside }: Schematic): string | null {
  if (!heard) return null;
  return mixedOutside ? t('Your mixer mixes') : t('Prisme mixes');
}

/** What a node of `schematic` says under its name: what is wrong with it, else what it is. */
function nodeNote(
  node: SchematicNode,
  schematic: Schematic,
): { note: string | null; wrong: boolean } {
  const wrong = (note: string) => ({ note, wrong: true });
  const is = (note: string | null) => ({ note, wrong: false });
  const inside = node.device ? node.device.side === 'inputs' : node.column === 'left';
  if (node.kind === 'computer') return is(inside ? t('Inputs') : t('Outputs'));
  if (node.kind === 'prisme') return is(whoMixes(schematic));
  if (node.kind !== 'device') return is(null);
  if (!node.present) return wrong(t('Unplugged'));
  const controller = node.device?.controller;
  if (controller && inside) {
    if (controller.access === 'held') return wrong(t('Used by another program'));
    if (controller.access === 'off') return wrong(t('Controller, off'));
    if (controller.taught === null) return is(t('Controller'));
    const n = controller.taught;
    return is(n === 0 ? t('Controller to set up') : t('Keys learnt: {n}', { n }));
  }
  const n = channelCount(node);
  return is(inside ? t('Sound card · {n} inputs', { n }) : t('Sound card · {n} outputs', { n }));
}

/** What a cable from `source` carries, whatever it goes to. */
const CARRIES: Partial<Record<CableSource['kind'], CableKind>> = {
  master: 'master',
  headphones: 'headphones',
  booth: 'booth',
  deck: 'deck',
  simulated: 'deck',
};

function carries({ end }: SchematicPort): CableKind | null {
  if (end.flow === 'source') {
    if (end.source.kind === 'control') return end.source.part.kind === 'deck' ? 'deck' : 'control';
    return CARRIES[end.source.kind] ?? null;
  }
  switch (end.sink.kind) {
    case 'deck':
      return 'deck';
    case 'mixer':
      return 'control';
    case 'record':
      return 'record';
    case 'mic':
    case 'aux':
      return 'live';
    default:
      return null;
  }
}

function deckOf({ end }: SchematicPort): number | null {
  if (end.flow === 'sink') return end.sink.kind === 'deck' ? end.sink.deck : null;
  return end.source.kind === 'deck' ? end.source.deck : null;
}

/** What the name of a port opens: the settings of what it is of, where it has some of its own. */
function opened(port: SchematicPort, linked: boolean): Drawer | null {
  if (port.device) return { kind: 'device', device: port.device };
  if (port.end.flow === 'source') return null;
  const { sink } = port.end;
  switch (sink.kind) {
    case 'deck':
      return { kind: 'deck', deck: sink.deck };
    case 'mixer':
      return { kind: 'mixer' };
    case 'mic':
    case 'aux':
      return linked ? { kind: 'live', source: sink.kind } : null;
    default:
      return null;
  }
}

const STATES: Record<PortState, () => string> = {
  free: () => t('free'),
  linked: () => t('cabled'),
  broken: () => t('cabled, away'),
};

const ORDER: Record<NodeColumn, number> = { left: 0, center: 1, right: 2 };

/** The ports of `schematic` by their ids, each with its node. */
export function portIndex(
  schematic: Schematic,
): ReadonlyMap<string, { node: SchematicNode; port: SchematicPort }> {
  return new Map(
    schematic.nodes.flatMap((node) => node.ports.map((port) => [port.id, { node, port }] as const)),
  );
}

/** The nodes of `schematic` from the left to the right, and its cables, as the page shows them. */
export function viewOf(schematic: Schematic): {
  nodes: readonly NodeView[];
  cables: readonly CableView[];
} {
  const index = portIndex(schematic);
  const name = (id: string) => {
    const found = index.get(id);
    return found ? portName(found.port, found.node).title : '';
  };
  const nodes = [...schematic.nodes]
    .sort((a, b) => ORDER[a.column] - ORDER[b.column])
    .map((node): NodeView => {
      const title = nodeTitle(node);
      const ports = node.ports.map((port): PortView => {
        const named = portName(port, node);
        const cable = schematic.cables.find((c) => c.from === port.id || c.to === port.id);
        return {
          id: port.id,
          flow: port.end.flow,
          title: named.title,
          note: named.note ?? null,
          state: port.state,
          kind: cable?.kind ?? carries(port),
          meter: port.meter,
          opens: opened(port, cable !== undefined),
          deck: deckOf(port),
          targets: port.targets,
          about: about(port),
          description: t('{node}: {port}, {state}', {
            node: title,
            port: named.title,
            state: STATES[port.state](),
          }),
        };
      });
      const device = node.device?.key ?? null;
      return {
        id: node.id,
        kind: node.kind,
        column: node.column,
        title,
        ...nodeNote(node, schematic),
        icon: PHONE && node.icon === 'computer' ? 'phone' : node.icon,
        ghost: !node.present,
        added: node.added,
        cables: node.device?.cables ?? false,
        device,
        opens: device && node.present ? { kind: 'device', device } : null,
        position: node.position,
        sinks: ports.filter((p) => p.flow === 'sink'),
        sources: ports.filter((p) => p.flow === 'source'),
      };
    });
  const cables = schematic.cables.map((cable) => ({
    ...cable,
    name: t('{from} to {to}', { from: name(cable.from), to: name(cable.to) }),
  }));
  return { nodes, cables };
}

/** What is wrong with a device, by the name it has on the page. */
function problemText(problem: RigProblem): string {
  const { name } = problem;
  switch (problem.kind) {
    case 'absent':
      return t('{name} is unplugged', { name });
    case 'beyond':
      return t('{name} has fewer channels than its cables ask', { name });
    case 'unused':
      return t('{name} is not used: its driver does not run beside the other cards', { name });
    case 'shut':
      return problem.side === 'inputs'
        ? t('The inputs of {name} do not open', { name })
        : t('The outputs of {name} do not open', { name });
    case 'held':
      return t('{model} is used by another program', { model: name });
    case 'off':
      return t('{name} is turned off', { name });
  }
}

/** How the wiring stands: the first thing wrong, with how many more there are; else that nothing is
 * heard. */
export function statusOf({ problems, heard }: Schematic): Status {
  const apart = problems.filter(
    (p, i) => problems.findIndex((q) => q.kind === p.kind && q.device === p.device) === i,
  );
  if (apart.length > 0) {
    const first = problemText(apart[0]);
    const n = apart.length - 1;
    return { ok: false, text: n > 0 ? t('{first} and {n} more', { first, n }) : first };
  }
  return heard ? { ok: true, text: t('Ready') } : { ok: false, text: t('No output is cabled') };
}

/** The cable that joins two ports, whichever is the source. */
export function joining(a: SchematicPort, b: SchematicPort): RigCable | null {
  if (a.end.flow === 'source' && b.end.flow === 'sink') {
    return { from: a.end.source, to: b.end.sink };
  }
  if (a.end.flow === 'sink' && b.end.flow === 'source') {
    return { from: b.end.source, to: a.end.sink };
  }
  return null;
}

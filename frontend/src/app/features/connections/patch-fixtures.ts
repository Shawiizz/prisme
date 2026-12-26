import type {
  CableKind,
  CableSink,
  CableSource,
  ControlPart,
  RigController,
  Schematic,
  SchematicCable,
  SchematicNode,
  SchematicPort,
} from '../../core/models/backend';

/** Schematics as the backend tells them, for the specs. */

export const FLX4: RigController = {
  key: 'flx4',
  port: 'DDJ-FLX4',
  model: 'Pioneer DDJ-FLX4',
  decks: [0, 1],
  twoSides: true,
  mixer: true,
  mixesInSoftware: true,
  access: 'open',
  taught: null,
};

const same = (a: unknown, b: unknown) => JSON.stringify(a) === JSON.stringify(b);

export const pair = (n: number) => ({ first: 2 * n, stereo: true });
export const output = (device: string, n = 0): CableSink => ({
  kind: 'output',
  device,
  span: pair(n),
});
export const input = (device: string, n = 0): CableSource => ({
  kind: 'input',
  device,
  span: pair(n),
});
export const control = (part: ControlPart, controller = 'flx4'): CableSource => ({
  kind: 'control',
  controller,
  part,
});

export function source(
  id: string,
  from: CableSource,
  more: Partial<SchematicPort> = {},
): SchematicPort {
  return port(id, { flow: 'source', source: from }, more);
}

export function sink(id: string, to: CableSink, more: Partial<SchematicPort> = {}): SchematicPort {
  return port(id, { flow: 'sink', sink: to }, more);
}

function port(id: string, end: SchematicPort['end'], more: Partial<SchematicPort>): SchematicPort {
  return {
    id,
    end,
    jack: null,
    name: null,
    card: null,
    device: null,
    state: 'free',
    meter: null,
    targets: [],
    ...more,
  };
}

export function node(
  id: string,
  ports: SchematicPort[],
  more: Partial<SchematicNode> = {},
): SchematicNode {
  return {
    id,
    kind: 'device',
    name: id,
    icon: 'card',
    device: null,
    present: true,
    added: false,
    column: 'right',
    position: null,
    ports,
    ...more,
  };
}

/** A side of a card, or of the controller that comes with it. */
export function side(
  key: string,
  of: 'inputs' | 'outputs',
  ports: SchematicPort[],
  more: Partial<SchematicNode> = {},
  controller: RigController | null = null,
): SchematicNode {
  return node(`${key}:${of}`, ports, {
    name: controller?.model ?? key,
    icon: controller ? 'controller' : 'card',
    device: { key, side: of, controller, cables: false },
    column: of === 'inputs' ? 'left' : 'right',
    ...more,
  });
}

/** What can be cabled to what, told on every port as the backend does. */
function joined(nodes: SchematicNode[]): SchematicNode[] {
  const takes = (from: CableSource, to: CableSink): boolean => {
    if (from.kind === 'control') return to.kind === (from.part.kind === 'deck' ? 'deck' : 'mixer');
    if (from.kind === 'input') return ['deck', 'mic', 'aux', 'record', 'output'].includes(to.kind);
    if (from.kind === 'simulated') return to.kind === 'deck' && to.deck === 0;
    return to.kind === 'output';
  };
  const ports = nodes.filter((n) => n.present).flatMap((n) => n.ports);
  const targets = ({ end }: SchematicPort) =>
    ports
      .filter((other) => {
        if (end.flow === 'source')
          return other.end.flow === 'sink' && takes(end.source, other.end.sink);
        return other.end.flow === 'source' && takes(other.end.source, end.sink);
      })
      .map((other) => other.id);
  return nodes.map((n) => ({
    ...n,
    ports: n.ports.map((p) => (n.present ? { ...p, targets: targets(p) } : p)),
  }));
}

const KINDS: Partial<Record<CableSource['kind'], CableKind>> = {
  master: 'master',
  headphones: 'headphones',
  booth: 'booth',
};

/** The schematic of `nodes` around Prisme, with the cables from a port to another in `laid`. */
export function schematic(
  nodes: SchematicNode[] = [],
  laid: readonly (readonly [string, string])[] = [],
  more: Partial<Schematic> = {},
): Schematic {
  const all = joined([PRISME, ...nodes]);
  const ports = new Map(all.flatMap((n) => n.ports.map((p) => [p.id, { p, n }] as const)));
  const cables = laid.map(([from, to]): SchematicCable => {
    const [a, b] = [ports.get(from)!, ports.get(to)!];
    if (a.p.end.flow !== 'source' || b.p.end.flow !== 'sink') throw new Error(`${from} > ${to}`);
    const [play, take] = [a.p.end.source, b.p.end.sink];
    return {
      id: `${from}>${to}`,
      from,
      to,
      kind: KINDS[play.kind] ?? (take.kind === 'mixer' ? 'control' : 'deck'),
      broken: !a.n.present || !b.n.present,
      cable: { from: play, to: take },
    };
  });
  const state = (id: string) => {
    const own = cables.filter((c) => c.from === id || c.to === id);
    return own.length === 0 ? 'free' : own.some((c) => c.broken) ? 'broken' : 'linked';
  };
  return {
    nodes: all.map((n) => ({ ...n, ports: n.ports.map((p) => ({ ...p, state: state(p.id) })) })),
    cables,
    problems: [],
    heard: cables.some((c) => same(c.cable.to.kind, 'output')),
    mixedOutside: false,
    decks: 2,
    ...more,
  };
}

const PRISME: SchematicNode = node(
  'prisme',
  [
    sink('deckA', { kind: 'deck', deck: 0 }),
    sink('deckB', { kind: 'deck', deck: 1 }),
    sink('mixer', { kind: 'mixer' }),
    sink('mic', { kind: 'mic' }),
    sink('aux', { kind: 'aux' }),
    sink('record', { kind: 'record' }),
    source('aloneA', { kind: 'deck', deck: 0 }, { meter: { kind: 'deck', deck: 0 } }),
    source('aloneB', { kind: 'deck', deck: 1 }, { meter: { kind: 'deck', deck: 1 } }),
    source('master', { kind: 'master' }, { meter: { kind: 'master' } }),
    source('headphones', { kind: 'headphones' }),
    source('booth', { kind: 'booth' }),
  ],
  { kind: 'prisme', name: 'Prisme', icon: 'prisme', column: 'center' },
);

/** A DDJ-FLX4 plugged into a computer that has a virtual cable. */
export const PLUGGED: SchematicNode[] = [
  side(
    'flx4',
    'inputs',
    [
      source('left', control({ kind: 'deck', deck: 0 })),
      source('right', control({ kind: 'deck', deck: 1 })),
      source('keys', control({ kind: 'mixer' })),
      source('flx4mic', input('flx4'), { jack: 'microphone' }),
    ],
    {},
    FLX4,
  ),
  side(
    'flx4',
    'outputs',
    [
      sink('speakers', output('flx4'), { jack: 'speakers' }),
      sink('phones', output('flx4', 1), { jack: 'headphones' }),
    ],
    {},
    FLX4,
  ),
  node(
    'computer:outputs',
    [
      sink('realtek', output('realtek'), {
        name: 'Speakers',
        card: 'Realtek(R) Audio',
        device: 'realtek',
      }),
      sink('cable', output('cable'), {
        name: 'CABLE Input',
        card: 'VB-Audio Virtual Cable',
        device: 'cable',
      }),
    ],
    { kind: 'computer', icon: 'computer', name: '' },
  ),
];

/** The same, cabled as one would. */
export const CABLED = [
  ['left', 'deckA'],
  ['right', 'deckB'],
  ['keys', 'mixer'],
  ['master', 'speakers'],
  ['headphones', 'phones'],
  ['headphones', 'cable'],
] as const;

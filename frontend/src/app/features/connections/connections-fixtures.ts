import type {
  CableKind,
  CableSink,
  CableSource,
  ChannelSpan,
  ControllerPart,
  DeviceSide,
  NodeColumn,
  PortEnd,
  PortMeter,
  PortState,
  RigCable,
  RigController,
  Schematic,
  SchematicCable,
  SchematicNode,
  SchematicPort,
} from '../../core/models/backend';

/** Schematics as the backend draws them, for the tests of what draws them again. */

const pair = (n: number): ChannelSpan => ({ first: 2 * n, stereo: true });

export const MASTER: CableSource = { kind: 'master' };
export const HEADPHONES: CableSource = { kind: 'headphones' };
export const deck = (n: number): CableSource => ({ kind: 'deck', deck: n });
export const input = (device: string, n: number): CableSource => ({
  kind: 'input',
  device,
  span: pair(n),
});
export const output = (device: string, n: number): CableSink => ({
  kind: 'output',
  device,
  span: pair(n),
});
export const intoDeck = (n: number): CableSink => ({ kind: 'deck', deck: n });

export const cableOf = (from: CableSource, to: CableSink): RigCable => ({ from, to });

const MASTER_METER: PortMeter = { kind: 'master' };

export function port(
  id: string,
  end: PortEnd,
  more: Partial<Omit<SchematicPort, 'id' | 'end'>> = {},
): SchematicPort {
  return { id, end, jack: null, state: 'free', meter: null, targets: [], ...more };
}

export function source(
  id: string,
  from: CableSource,
  more: Partial<Omit<SchematicPort, 'id' | 'end'>> = {},
): SchematicPort {
  return port(id, { flow: 'source', source: from }, more);
}

export function sink(
  id: string,
  to: CableSink,
  more: Partial<Omit<SchematicPort, 'id' | 'end'>> = {},
): SchematicPort {
  return port(id, { flow: 'sink', sink: to }, more);
}

export function control(id: string, part: ControllerPart): SchematicPort {
  return port(id, { flow: 'control', part }, { state: 'linked' });
}

export function node(
  id: string,
  ports: SchematicPort[],
  more: Partial<Omit<SchematicNode, 'id' | 'ports'>> = {},
): SchematicNode {
  return {
    kind: 'device',
    name: id,
    icon: 'card',
    device: null,
    present: true,
    column: 'right',
    position: null,
    ...more,
    id,
    ports,
  };
}

/** A node of a device: its `side`. */
export function cardSide(
  key: string,
  side: DeviceSide,
  ports: SchematicPort[],
  more: Partial<Omit<SchematicNode, 'id' | 'ports' | 'device'>> & {
    controller?: RigController | null;
    computer?: boolean;
  } = {},
): SchematicNode {
  const { controller = null, computer = false, ...rest } = more;
  const column: NodeColumn = side === 'inputs' ? 'left' : 'right';
  return node(`device:${key}:${side}`, ports, {
    name: key,
    column,
    device: { key, side, controller, computer },
    ...rest,
  });
}

export function cable(
  from: string,
  to: string,
  kind: CableKind,
  rig: RigCable | null,
  broken = false,
): SchematicCable {
  return { id: `${from}>${to}`, from, to, kind, broken, cable: rig };
}

export function schematic(parts: Partial<Schematic>): Schematic {
  return {
    nodes: [],
    cables: [],
    add: [
      { item: 'booth', added: false },
      { item: 'mic', added: false },
      { item: 'aux', added: false },
      { item: 'record', added: false },
      { item: 'simulated', added: false },
    ],
    others: [],
    problems: [],
    mixing: 'software',
    mayMixOutside: false,
    decks: 2,
    offers: [],
    ...parts,
  };
}

/** `found` with one input of the pair `n` of the card UMC plugged into the microphone. */
export function withMic(found: Schematic, first: number): Schematic {
  const span: ChannelSpan = { first, stereo: false };
  const from: CableSource = { kind: 'input', device: 'UMC', span };
  const at = `device:UMC:inputs|pair${Math.floor(first / 2)}`;
  return {
    ...found,
    nodes: found.nodes.map((n) =>
      n.kind === 'prisme'
        ? { ...n, ports: [...n.ports, sink('prisme|mic', { kind: 'mic' }, { state: 'linked' })] }
        : n,
    ),
    cables: [...found.cables, cable(at, 'prisme|mic', 'live', cableOf(from, { kind: 'mic' }))],
  };
}

const FLX4: RigController = {
  port: 'DDJ-FLX4',
  model: 'DDJ-FLX4',
  mixesInSoftware: true,
  mixesHeadphones: true,
  sides: [
    { half: 'left', decks: [0] },
    { half: 'right', decks: [1] },
  ],
  open: true,
};
const FLX4_IN = 'device:DDJ-FLX4:inputs';
const FLX4_OUT = 'device:DDJ-FLX4:outputs';

/** A controller that drives the decks and the mixer, the master and the headphones cabled to its
 * sound card: all there is. */
export function flx4(): Schematic {
  const outputs = [`${FLX4_OUT}|pair0`, `${FLX4_OUT}|pair1`];
  return schematic({
    nodes: [
      node(
        'prisme',
        [
          sink('prisme|input0', intoDeck(0), { state: 'linked' }),
          sink('prisme|input1', intoDeck(1), { state: 'linked' }),
          port('prisme|mixer', { flow: 'mixer' }, { state: 'linked' }),
          source('prisme|master', MASTER, {
            state: 'linked',
            meter: MASTER_METER,
            targets: outputs,
          }),
          source('prisme|headphones', HEADPHONES, { state: 'linked', targets: outputs }),
        ],
        { kind: 'prisme', name: 'Prisme', icon: 'prisme', column: 'center' },
      ),
      cardSide(
        'DDJ-FLX4',
        'inputs',
        [
          control(`${FLX4_IN}|left`, 'left'),
          control(`${FLX4_IN}|right`, 'right'),
          control(`${FLX4_IN}|centre`, 'centre'),
        ],
        { icon: 'controller', controller: FLX4 },
      ),
      cardSide(
        'DDJ-FLX4',
        'outputs',
        [
          sink(outputs[0], output('DDJ-FLX4', 0), {
            jack: 'speakers',
            state: 'linked',
            targets: ['prisme|master', 'prisme|headphones'],
          }),
          sink(outputs[1], output('DDJ-FLX4', 1), {
            jack: 'headphones',
            state: 'linked',
            targets: ['prisme|master', 'prisme|headphones'],
          }),
        ],
        { icon: 'controller', controller: FLX4 },
      ),
    ],
    cables: [
      cable('prisme|master', outputs[0], 'master', cableOf(MASTER, output('DDJ-FLX4', 0))),
      cable(
        'prisme|headphones',
        outputs[1],
        'headphones',
        cableOf(HEADPHONES, output('DDJ-FLX4', 1)),
      ),
      cable(`${FLX4_IN}|left`, 'prisme|input0', 'deck', null),
      cable(`${FLX4_IN}|right`, 'prisme|input1', 'deck', null),
      cable(`${FLX4_IN}|centre`, 'prisme|mixer', 'control', null),
    ],
  });
}

/** A card that comes into the decks, each on outputs of its own for a mixer of the DJ's, who asked
 * for the headphones too; or the same with the card `away`. */
export function vinyl(away = false): Schematic {
  const present: Partial<SchematicNode> = { present: !away };
  const state: PortState = away ? 'broken' : 'linked';
  const outs = (n: number) => `device:UMC:outputs|pair${n}`;
  const ins = (n: number) => `device:UMC:inputs|pair${n}`;
  const targets = away ? [] : undefined;
  return schematic({
    mixing: 'external',
    mayMixOutside: true,
    nodes: [
      node(
        'prisme',
        [
          sink('prisme|input0', intoDeck(0), {
            state,
            targets: targets ?? [ins(0), ins(1)],
          }),
          sink('prisme|input1', intoDeck(1), {
            state,
            targets: targets ?? [ins(0), ins(1)],
          }),
          source('prisme|deck0', deck(0), {
            state,
            meter: { kind: 'deck', deck: 0 },
            targets: targets ?? [outs(0), outs(1)],
          }),
          source('prisme|deck1', deck(1), {
            state,
            meter: { kind: 'deck', deck: 1 },
            targets: targets ?? [outs(0), outs(1)],
          }),
          source('prisme|headphones', HEADPHONES, { targets: targets ?? [outs(0), outs(1)] }),
        ],
        { kind: 'prisme', name: 'Prisme', icon: 'prisme', column: 'center' },
      ),
      cardSide(
        'UMC',
        'inputs',
        [
          source(ins(0), input('UMC', 0), {
            state,
            targets: targets ?? ['prisme|input0', 'prisme|input1'],
          }),
          source(ins(1), input('UMC', 1), {
            state,
            targets: targets ?? ['prisme|input0', 'prisme|input1'],
          }),
        ],
        present,
      ),
      cardSide(
        'UMC',
        'outputs',
        [
          sink(outs(0), output('UMC', 0), {
            state,
            targets: targets ?? ['prisme|headphones', 'prisme|deck0', 'prisme|deck1'],
          }),
          sink(outs(1), output('UMC', 1), {
            state,
            targets: targets ?? ['prisme|headphones', 'prisme|deck0', 'prisme|deck1'],
          }),
        ],
        present,
      ),
    ],
    cables: [
      cable(ins(0), 'prisme|input0', 'deck', cableOf(input('UMC', 0), intoDeck(0)), away),
      cable(ins(1), 'prisme|input1', 'deck', cableOf(input('UMC', 1), intoDeck(1)), away),
      cable('prisme|deck0', outs(0), 'deck', cableOf(deck(0), output('UMC', 0)), away),
      cable('prisme|deck1', outs(1), 'deck', cableOf(deck(1), output('UMC', 1)), away),
    ],
    problems: away ? [{ kind: 'absent', device: 'UMC', name: 'UMC' }] : [],
  });
}

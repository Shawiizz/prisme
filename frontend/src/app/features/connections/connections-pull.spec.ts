import type { Schematic } from '../../core/models/backend';
import { Pull, beginPull, cableName, dropOutcome, soleCable, staysAt } from './connections-pull';
import {
  HEADPHONES,
  MASTER,
  cable,
  cableOf,
  flx4,
  output,
  schematic,
  vinyl,
} from './connections-fixtures';

const FLX4_OUT = 'device:DDJ-FLX4:outputs';

/** `flx4` with the master on both pairs: a port with two cables. */
function bothPairs(): Schematic {
  const found = flx4();
  return {
    ...found,
    cables: [
      ...found.cables,
      cable('prisme|master', `${FLX4_OUT}|pair1`, 'master', cableOf(MASTER, output('DDJ-FLX4', 1))),
    ],
  };
}

describe('what a press takes in hand', () => {
  it('is a new cable from a port that has none, to the ports it can go to', () => {
    const pull = beginPull(vinyl(), 'prisme|headphones')!;
    expect(pull).toEqual({
      grabbed: 'prisme|headphones',
      anchor: 'prisme|headphones',
      lifted: null,
      targets: ['device:UMC:outputs|pair0', 'device:UMC:outputs|pair1'],
    });
  });

  it('is another cable where something plays from, whatever is plugged there', () => {
    const pull = beginPull(flx4(), 'prisme|master')!;
    expect(pull.lifted).toBeNull();
    expect(pull.targets).toEqual([`${FLX4_OUT}|pair0`, `${FLX4_OUT}|pair1`]);
  });

  it('is the cable that is alone where it arrives, to put on ports like either of its ends', () => {
    const found = flx4();
    const pull = beginPull(found, `${FLX4_OUT}|pair0`)!;
    expect(pull.lifted).toBe(found.cables[0]);
    expect(pull.grabbed).toBe(`${FLX4_OUT}|pair0`);
    expect(pull.anchor).toBe('prisme|master');
    expect(pull.targets).toEqual([
      `${FLX4_OUT}|pair0`,
      `${FLX4_OUT}|pair1`,
      'prisme|master',
      'prisme|headphones',
    ]);
  });

  it('is a new cable from a port where several arrive, none picked up', () => {
    const pull = beginPull(bothPairs(), `${FLX4_OUT}|pair1`)!;
    expect(pull.lifted).toBeNull();
    expect(pull.anchor).toBe(`${FLX4_OUT}|pair1`);
  });

  it('is nothing on what a controller drives, on a port that goes nowhere, on one that is not there', () => {
    expect(beginPull(flx4(), 'prisme|mixer')).toBeNull();
    expect(beginPull(flx4(), 'device:DDJ-FLX4:inputs|left')).toBeNull();
    expect(beginPull(schematic({}), 'prisme|master')).toBeNull();
    const [, card] = flx4().nodes;
    const lone = schematic({
      nodes: [{ ...card, ports: [{ ...card.ports[0], state: 'free', targets: [] }] }],
    });
    expect(beginPull(lone, card.ports[0].id)).toBeNull();
  });

  it('is a cable that can only be cut when the other end is of a device that is away', () => {
    const pull = beginPull(vinyl(true), 'device:UMC:outputs|pair0')!;
    expect(pull.lifted?.id).toBe('prisme|deck0>device:UMC:outputs|pair0');
    expect(pull.targets).toEqual([]);
    expect(beginPull(vinyl(true), 'prisme|deck0')).toBeNull();
  });

  it('finds the cable that is alone on a port', () => {
    expect(soleCable(flx4(), 'prisme|master')?.kind).toBe('master');
    expect(soleCable(bothPairs(), 'prisme|master')).toBeNull();
    expect(soleCable(flx4(), 'prisme|mixer')).toBeNull();
  });
});

describe('what letting go does', () => {
  it('lays a new cable from a source to the sink it is dropped on', () => {
    const found = vinyl();
    const pull = beginPull(found, 'prisme|headphones')!;
    expect(dropOutcome(found, pull, 'device:UMC:outputs|pair1')).toEqual({
      kind: 'connect',
      cable: cableOf(HEADPHONES, output('UMC', 1)),
      replaced: null,
    });
  });

  it('lays a new cable from a sink to the source it is dropped on, the same way round', () => {
    const sink = `${FLX4_OUT}|pair0`;
    const pull: Pull = {
      grabbed: sink,
      anchor: sink,
      lifted: null,
      targets: ['prisme|headphones'],
    };
    expect(dropOutcome(flx4(), pull, 'prisme|headphones')).toEqual({
      kind: 'connect',
      cable: cableOf(HEADPHONES, output('DDJ-FLX4', 0)),
      replaced: null,
    });
  });

  it('moves a cable held by its sink end to another sink, the old one replaced', () => {
    const found = flx4();
    const pull = beginPull(found, `${FLX4_OUT}|pair0`)!;
    expect(dropOutcome(found, pull, `${FLX4_OUT}|pair1`)).toEqual({
      kind: 'connect',
      cable: cableOf(MASTER, output('DDJ-FLX4', 1)),
      replaced: cableOf(MASTER, output('DDJ-FLX4', 0)),
    });
  });

  it('lays a cable beside the one plugged where something plays from', () => {
    const found = flx4();
    const pull = beginPull(found, 'prisme|master')!;
    expect(dropOutcome(found, pull, `${FLX4_OUT}|pair1`)).toEqual({
      kind: 'connect',
      cable: cableOf(MASTER, output('DDJ-FLX4', 1)),
      replaced: null,
    });
  });

  it('moves the other end of a cable put on a port like it, the end held staying', () => {
    const found = flx4();
    const pull = beginPull(found, `${FLX4_OUT}|pair0`)!;
    expect(dropOutcome(found, pull, 'prisme|headphones')).toEqual({
      kind: 'connect',
      cable: cableOf(HEADPHONES, output('DDJ-FLX4', 0)),
      replaced: cableOf(MASTER, output('DDJ-FLX4', 0)),
    });
  });

  it('changes nothing for a cable put back where it was, or one that is there already', () => {
    const found = flx4();
    const pull = beginPull(found, `${FLX4_OUT}|pair0`)!;
    expect(dropOutcome(found, pull, `${FLX4_OUT}|pair0`)).toEqual({ kind: 'none' });
    expect(dropOutcome(found, pull, 'prisme|master')).toEqual({ kind: 'none' });
    const twice = bothPairs();
    expect(dropOutcome(twice, beginPull(twice, 'prisme|master')!, `${FLX4_OUT}|pair1`)).toEqual({
      kind: 'none',
    });
  });

  it('cuts a cable picked up that is dropped over nothing or over a port it cannot go to', () => {
    const found = flx4();
    const pull = beginPull(found, `${FLX4_OUT}|pair0`)!;
    const cut = { kind: 'cut', cable: cableOf(MASTER, output('DDJ-FLX4', 0)) };
    expect(dropOutcome(found, pull, null)).toEqual(cut);
    expect(dropOutcome(found, pull, 'prisme|mixer')).toEqual(cut);
  });

  it('does nothing for a new cable dropped over nothing', () => {
    const found = vinyl();
    const pull = beginPull(found, 'prisme|headphones')!;
    expect(dropOutcome(found, pull, null)).toEqual({ kind: 'none' });
    expect(dropOutcome(found, pull, 'prisme|deck0')).toEqual({ kind: 'none' });
  });
});

describe('the end of a cable that stays', () => {
  it('is the other end for a port like the one held, the one held for any other', () => {
    expect(staysAt('sink', 'sink')).toBe('anchor');
    expect(staysAt('sink', 'source')).toBe('grabbed');
    expect(staysAt('source', 'source')).toBe('anchor');
  });
});

describe('the name of a cable', () => {
  it('is the port of Prisme it joins', () => {
    const found = vinyl();
    expect(cableName(found, found.cables[0])).toBe('Deck A');
    expect(cableName(found, found.cables[3])).toBe('Deck B');
    const other = flx4();
    expect(cableName(other, other.cables[1])).toBe('Headphones');
  });
});

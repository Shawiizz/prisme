import type {
  ControllerAccess,
  RigProblem,
  Schematic,
  SchematicNode,
} from '../../core/models/backend';
import { NodeView, statusOf, viewOf } from './patch';
import {
  CABLED,
  FLX4,
  PLUGGED,
  control,
  input,
  node,
  output,
  schematic,
  side,
  sink,
  source,
} from './patch-fixtures';

const nodeOf = (nodes: readonly NodeView[], id: string) => nodes.find((n) => n.id === id)!;
const named = ({ sinks, sources }: NodeView) =>
  [...sinks, ...sources].map((p) => [p.title, p.note]);
/** `n` alone beside Prisme, as the page shows it. */
const shown = (n: SchematicNode) => nodeOf(viewOf(schematic([n])).nodes, n.id);

describe('the view of the connections', () => {
  it('has what comes in on the left of Prisme and what plays on its right', () => {
    const { nodes } = viewOf(schematic(PLUGGED));
    expect(nodes.map((n) => n.id)).toEqual([
      'flx4:inputs',
      'prisme',
      'flx4:outputs',
      'computer:outputs',
    ]);
  });

  it('names what a controller has by what it is on it', () => {
    const { nodes } = viewOf(schematic(PLUGGED));
    expect(named(nodeOf(nodes, 'flx4:inputs'))).toEqual([
      ['Left side', null],
      ['Right side', null],
      ['Faders and knobs', null],
      ['Microphone', 'Inputs 1-2'],
    ]);
    expect(named(nodeOf(nodes, 'flx4:outputs'))).toEqual([
      ['Speakers', 'Outputs 1-2'],
      ['Headphones', 'Outputs 3-4'],
    ]);
  });

  it('tells the decks of a controller by their numbers, where it has more than two or no sides', () => {
    const parts = [0, 1, 2, 3].map((deck) => source(`d${deck}`, control({ kind: 'deck', deck })));
    const four = { ...FLX4, decks: [0, 1, 2, 3] };
    expect(named(shown(side('sx', 'inputs', parts, {}, four)))).toEqual([
      ['Left side', 'Deck 1'],
      ['Right side', 'Deck 2'],
      ['Left side', 'Deck 3'],
      ['Right side', 'Deck 4'],
    ]);
    const block = { ...FLX4, twoSides: false, mixesInSoftware: false };
    const keys = [parts[0], source('keys', control({ kind: 'mixer' }))];
    expect(named(shown(side('dv1', 'inputs', keys, {}, block)))).toEqual([
      ['Deck 1', null],
      ['Other keys', null],
    ]);
  });

  it('names what the computer has as its system does, with the card or the program it is of', () => {
    const { nodes } = viewOf(schematic(PLUGGED));
    const computer = nodeOf(nodes, 'computer:outputs');
    expect([computer.title, computer.note]).toEqual(['Computer', 'Outputs']);
    expect(named(computer)).toEqual([
      ['Speakers', 'Realtek(R) Audio'],
      ['CABLE Input', 'VB-Audio Virtual Cable'],
    ]);
    expect(computer.sinks[1].opens).toEqual({ kind: 'device', device: 'cable' });
  });

  it('counts the channels of a card, and numbers them as it prints them', () => {
    const mono = source('two', { kind: 'input', device: 'umc', span: { first: 2, stereo: false } });
    const umc = shown(side('umc', 'inputs', [source('one', input('umc')), mono]));
    expect(umc.note).toBe('Sound card · 3 inputs');
    expect(named(umc)).toEqual([
      ['Inputs 1-2', null],
      ['Input 3', null],
    ]);
  });

  it('says under Prisme who mixes, once something is heard', () => {
    const note = (laid: Schematic) => nodeOf(viewOf(laid).nodes, 'prisme').note;
    expect(note(schematic(PLUGGED))).toBeNull();
    expect(note(schematic(PLUGGED, CABLED))).toBe('Prisme mixes');
    expect(note(schematic(PLUGGED, CABLED, { mixedOutside: true }))).toBe('Your mixer mixes');
  });

  it('says what is wrong with a device under its name', () => {
    const ports = [sink('out', output('umc'))];
    const note = (n: SchematicNode) => {
      const { note, wrong } = shown(n);
      return [note, wrong];
    };
    expect(note(side('umc', 'outputs', ports))).toEqual(['Sound card · 2 outputs', false]);
    expect(note(side('umc', 'outputs', ports, { present: false }))).toEqual(['Unplugged', true]);
    const left = [source('left', control({ kind: 'deck', deck: 0 }))];
    const flx4 = (access: ControllerAccess) =>
      note(side('flx4', 'inputs', left, {}, { ...FLX4, access }));
    expect(flx4('off')).toEqual(['Controller, off', true]);
    expect(flx4('held')).toEqual(['Used by another program', true]);
    expect(flx4('unopened')).toEqual(['Controller', false]);
  });

  it('shows a controller Prisme does not know, with what it was taught', () => {
    const unknown = (taught: number) =>
      shown(side('mix', 'inputs', [], {}, { ...FLX4, model: 'MIDI Mix', decks: [], taught }));
    expect(unknown(0)).toMatchObject({ title: 'MIDI Mix', note: 'Controller to set up' });
    expect(unknown(12).note).toBe('Keys learnt: 12');
    expect(unknown(0).opens).toEqual({ kind: 'device', device: 'mix' });
  });

  it('colours a port by its cable, and tells it to a reader of the screen', () => {
    const { nodes, cables } = viewOf(schematic(PLUGGED, CABLED));
    const cable = nodeOf(nodes, 'computer:outputs').sinks[1];
    expect(cable).toMatchObject({ kind: 'headphones', state: 'linked' });
    expect(cable.description).toBe('Computer: CABLE Input, cabled');
    expect(nodeOf(nodes, 'prisme').sinks[2]).toMatchObject({ kind: 'control', title: 'Mixing' });
    expect(cables.at(-1)?.name).toBe('Headphones to CABLE Input');
  });

  it('tells what each port of Prisme is for, not those of the devices', () => {
    const { nodes } = viewOf(schematic(PLUGGED, CABLED));
    const { sinks, sources } = nodeOf(nodes, 'prisme');
    expect([...sinks, ...sources].filter((port) => !port.about)).toEqual([]);
    expect(nodeOf(nodes, 'computer:outputs').sinks.map((port) => port.about)).toEqual([null, null]);
  });

  it('opens the settings of the microphone once something is plugged into it', () => {
    const mic = (laid: readonly (readonly [string, string])[]) =>
      nodeOf(viewOf(schematic(PLUGGED, laid)).nodes, 'prisme').sinks[3].opens;
    expect(mic([])).toBeNull();
    expect(mic([['flx4mic', 'mic']])).toEqual({ kind: 'live', source: 'mic' });
  });
});

describe('how the wiring stands', () => {
  it('is ready once something plays on an output', () => {
    expect(statusOf(schematic(PLUGGED))).toEqual({ ok: false, text: 'No output is cabled' });
    expect(statusOf(schematic(PLUGGED, CABLED))).toEqual({ ok: true, text: 'Ready' });
  });

  it('is the first thing wrong, once for a device, and how many more', () => {
    const problems = [
      { kind: 'absent', device: 'umc', name: 'UMC404HD' },
      { kind: 'absent', device: 'umc', name: 'UMC404HD' },
      { kind: 'unused', device: 'cable', name: 'CABLE Input' },
    ] as const;
    const status = (n: number) =>
      statusOf(schematic(PLUGGED, CABLED, { problems: problems.slice(0, n) })).text;
    expect(status(2)).toBe('UMC404HD is unplugged');
    expect(status(3)).toBe('UMC404HD is unplugged and 1 more');
  });

  it('says why a cable carries nothing', () => {
    const text = (problem: RigProblem) =>
      statusOf(schematic(PLUGGED, CABLED, { problems: [problem] })).text;
    const [umc, flx4] = [
      { device: 'umc', name: 'UMC404HD' },
      { device: 'flx4', name: 'Pioneer DDJ-FLX4' },
    ];
    expect(text({ kind: 'shut', ...umc, side: 'inputs' })).toBe(
      'The inputs of UMC404HD do not open',
    );
    expect(text({ kind: 'held', ...flx4 })).toBe('Pioneer DDJ-FLX4 is used by another program');
    expect(text({ kind: 'off', ...flx4 })).toBe('Pioneer DDJ-FLX4 is turned off');
  });
});

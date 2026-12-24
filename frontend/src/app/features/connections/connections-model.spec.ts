import type { OfferPart, Schematic, SchematicNode } from '../../core/models/backend';
import {
  addMenu,
  buildView,
  mixers,
  nodeSubtitle,
  nodeTitle,
  portIndex,
  portLabel,
  statusOf,
} from './connections-model';
import { flx4, node, port, schematic, cardSide, vinyl } from './connections-fixtures';

type View = ReturnType<typeof buildView>;

/** The node `id` of `found`. */
function nodeOf(found: Schematic, id: string): SchematicNode {
  return found.nodes.find((n) => n.id === id)!;
}

function portsOf(view: View, id: string) {
  const found = view.nodes.find((n) => n.id === id)!;
  return [...found.left, ...found.right];
}

describe('the view of the schematic', () => {
  it('lays the nodes out from the left to the right', () => {
    expect(buildView(vinyl()).nodes.map((n) => n.id)).toEqual([
      'device:UMC:inputs',
      'prisme',
      'device:UMC:outputs',
    ]);
  });

  it('names the ports of a controller by what they are on it, those of a card as it prints its channels', () => {
    const view = buildView(flx4());
    expect(portsOf(view, 'prisme').map((p) => p.label)).toEqual([
      'Deck A',
      'Deck B',
      'Mixing',
      'Master',
      'Headphones',
    ]);
    expect(portsOf(view, 'device:DDJ-FLX4:inputs').map((p) => p.label)).toEqual([
      'Left side',
      'Right side',
      'Faders and knobs',
    ]);
    expect(portsOf(view, 'device:DDJ-FLX4:outputs').map((p) => p.label)).toEqual([
      'Speakers',
      'Headphones',
    ]);
    const decks = buildView(vinyl());
    expect(portsOf(decks, 'prisme').map((p) => p.label)).toEqual([
      'Deck A',
      'Deck B',
      'Deck A',
      'Deck B',
      'Headphones',
    ]);
    expect(portsOf(decks, 'device:UMC:inputs').map((p) => p.label)).toEqual([
      'Inputs 1-2',
      'Inputs 3-4',
    ]);
  });

  it('counts a single channel from 1, as a card prints it', () => {
    const mono = { first: 2, stereo: false };
    const found = schematic({
      nodes: [
        cardSide('Mic', 'inputs', [
          port('in', { flow: 'source', source: { kind: 'input', device: 'Mic', span: mono } }),
        ]),
        cardSide('Spk', 'outputs', [
          port('out', { flow: 'sink', sink: { kind: 'output', device: 'Spk', span: mono } }),
        ]),
      ],
    });
    const index = portIndex(found);
    const label = (id: string) => portLabel(index.get(id)!.port);
    expect([label('in'), label('out')]).toEqual(['Input 3', 'Output 3']);
  });

  it('says what each card is under its name, and that it is unplugged when it is', () => {
    expect(nodeSubtitle(nodeOf(vinyl(), 'device:UMC:inputs'))).toBe('Sound card · inputs');
    expect(nodeSubtitle(nodeOf(vinyl(), 'device:UMC:outputs'))).toBe('Sound card · outputs');
    expect(nodeSubtitle(nodeOf(vinyl(true), 'device:UMC:inputs'))).toBe(
      'Sound card · inputs · unplugged',
    );
    expect(nodeSubtitle(nodeOf(flx4(), 'device:DDJ-FLX4:inputs'))).toBe('Controller');
    expect(nodeSubtitle(nodeOf(flx4(), 'device:DDJ-FLX4:outputs'))).toBe('Sound card');
    expect(nodeSubtitle(node('simulated', [], { kind: 'simulated' }))).toBe('To try');
    expect(nodeSubtitle(nodeOf(flx4(), 'prisme'))).toBeNull();
  });

  it('calls the computer the computer, and says what plays its sound if that is not its own card', () => {
    const computer = (name: string) =>
      cardSide('computer', 'outputs', [], { name, computer: true });
    expect([nodeTitle(computer('')), nodeSubtitle(computer(''))]).toEqual(['Computer', null]);
    const headset = computer('WH-1000XM4');
    expect([nodeTitle(headset), nodeSubtitle(headset)]).toEqual(['Computer', 'WH-1000XM4']);
  });

  it('says in the settings of a device what it is, whichever side they are opened from', () => {
    const about = (found: Schematic) => buildView(found).nodes.map((n) => n.about);
    expect(about(flx4())).toEqual(['Controller and sound card', null, 'Controller and sound card']);
    const silent = flx4().nodes.filter((n) => n.id !== 'device:DDJ-FLX4:outputs');
    expect(about({ ...flx4(), nodes: silent })).toEqual(['Controller', null]);
  });

  it('names Prisme’s mixer by the controller that drives it, while it does', () => {
    expect(mixers(vinyl())).toEqual({ software: 'Prisme', external: 'Hardware mixer' });
    expect(mixers(flx4()).software).toBe('DDJ-FLX4');
    const off = flx4();
    off.nodes.forEach(
      (n) => n.device && (n.device.controller = { ...n.device.controller!, open: false }),
    );
    expect(mixers(off).software).toBe('Prisme');
  });

  it('says on a device’s port what is at the other end, unless it has that very name', () => {
    const tags = (found: Schematic, id: string) => portsOf(buildView(found), id).map((p) => p.tag);
    expect(tags(vinyl(), 'device:UMC:inputs')).toEqual(['Deck A', 'Deck B']);
    expect(tags(vinyl(), 'device:UMC:outputs')).toEqual(['Deck A', 'Deck B']);
    expect(tags(vinyl(), 'prisme')).toEqual([null, null, null, null, null]);
    expect(tags(flx4(), 'device:DDJ-FLX4:inputs')).toEqual(['Deck A', 'Deck B', 'Mixing']);
    expect(tags(flx4(), 'device:DDJ-FLX4:outputs')).toEqual(['Master', null]);
  });

  it('shows on a card’s output the level of what plays on it', () => {
    const meters = (found: Schematic, id: string) =>
      portsOf(buildView(found), id).map((p) => p.meter);
    expect(meters(vinyl(), 'device:UMC:outputs')).toEqual([
      { kind: 'deck', deck: 0 },
      { kind: 'deck', deck: 1 },
    ]);
    expect(meters(flx4(), 'device:DDJ-FLX4:outputs')).toEqual([{ kind: 'master' }, null]);
  });

  it('colours a port by what its cable carries, and leaves alone what a controller drives', () => {
    const ports = portsOf(buildView(flx4()), 'prisme');
    expect(ports.map((p) => p.kind)).toEqual(['deck', 'deck', 'control', 'master', 'headphones']);
    expect(ports.map((p) => p.fixed)).toEqual([false, false, true, false, false]);
    const parts = portsOf(buildView(flx4()), 'device:DDJ-FLX4:inputs');
    expect(parts.every((p) => p.fixed)).toBe(true);
  });

  it('puts what leaves a node on its right, what arrives on its left', () => {
    const [driving, prisme, card] = buildView(flx4()).nodes;
    expect([driving.left.length, driving.right.length]).toEqual([0, 3]);
    expect([prisme.left.length, prisme.right.length]).toEqual([3, 2]);
    expect([card.left.length, card.right.length]).toEqual([2, 0]);
  });

  it('knows the deck at each end of its line, and what a reader of the screen is told', () => {
    const hub = buildView(vinyl()).nodes.find((n) => n.id === 'prisme')!;
    expect(hub.left.map((p) => p.deck)).toEqual([0, 1]);
    expect(hub.right.map((p) => p.deck)).toEqual([0, 1, null]);
    expect(hub.left[0].description).toBe('Prisme: Deck A, cabled');
    expect(hub.right[2].description).toBe('Prisme: Headphones, free');
    const away = buildView(vinyl(true)).nodes.find((n) => n.id === 'device:UMC:inputs')!;
    expect(away.ghost).toBe(true);
    expect(away.right[0].description).toBe('UMC: Inputs 1-2, device away');
  });

  it('keeps every cable, with what cuts those of the DJ', () => {
    expect(buildView(flx4()).cables.map((c) => [c.kind, c.cable !== null])).toEqual([
      ['master', true],
      ['headphones', true],
      ['deck', false],
      ['deck', false],
      ['control', false],
    ]);
  });
});

describe('the status', () => {
  it('says all is cabled when nothing is wrong', () => {
    expect(statusOf(flx4())).toEqual({ ok: true, text: 'Everything is cabled' });
  });

  it('tells the first thing wrong, once for a device, and how many more', () => {
    const away = vinyl(true);
    expect(statusOf(away)).toEqual({ ok: false, text: 'UMC is unplugged' });
    const several: Schematic = {
      ...away,
      problems: [
        { kind: 'absent', device: 'UMC', name: 'UMC' },
        { kind: 'absent', device: 'UMC', name: 'UMC' },
        { kind: 'beyond', device: 'Mic', name: 'Mic' },
        { kind: 'absent', device: 'DDJ', name: 'DDJ' },
      ],
    };
    expect(statusOf(several).text).toBe('UMC is unplugged and 2 more');
    const beyond = statusOf({
      ...away,
      problems: [{ kind: 'beyond', device: 'Mic', name: 'Mic' }],
    });
    expect(beyond.text).toBe('Mic has fewer channels than its cables ask');
  });

  it('asks whether a device plugged in does what it is good for', () => {
    const asked = (part: OfferPart) =>
      statusOf({ ...flx4(), offers: [{ key: 'umc', name: 'UMC404HD', part }] });
    expect(asked('sound')).toEqual({ ok: false, text: 'Play on UMC404HD?' });
    expect(asked('inputs')).toEqual({ ok: false, text: 'Plug UMC404HD into the decks?' });
  });

  it('tells a device that is cabled and that the audio cannot open yet', () => {
    const unused = statusOf({
      ...flx4(),
      problems: [{ kind: 'unused', device: 'a', name: 'HDMI' }],
    });
    expect(unused.text).toBe('HDMI is not used: its driver does not run beside the other cards');
  });

  it('names a device as the page does', () => {
    const computer = cardSide('computer', 'outputs', [], { computer: true });
    const wrong: Schematic = {
      ...flx4(),
      nodes: [...flx4().nodes, computer],
      problems: [{ kind: 'beyond', device: 'computer', name: 'Speakers (Realtek)' }],
    };
    expect(statusOf(wrong).text).toBe('Computer has fewer channels than its cables ask');
  });

  it('is in the view', () => {
    expect(buildView(vinyl(true)).status).toEqual(statusOf(vinyl(true)));
  });
});

describe('the menu that adds', () => {
  it('offers each item, told whether it is on already', () => {
    const add = [
      { item: 'booth', added: true },
      { item: 'mic', added: false },
    ] as const;
    expect(addMenu({ ...flx4(), add: [...add] })).toEqual([
      { kind: 'item', item: 'booth', label: 'Booth', note: 'output', added: true },
      { kind: 'item', item: 'mic', label: 'Microphone', note: 'input', added: false },
    ]);
  });

  it('offers the devices plugged in that nothing is cabled to, before the items', () => {
    const entries = addMenu({
      ...flx4(),
      add: [{ item: 'mic', added: false }],
      others: [{ key: 'hdmi', name: 'HDMI', allInOne: false }],
    });
    expect(entries).toEqual([
      { kind: 'device', device: 'hdmi', label: 'HDMI', note: 'plugged in' },
      { kind: 'item', item: 'mic', label: 'Microphone', note: 'input', added: false },
    ]);
  });

  it('is in the view', () => {
    expect(buildView(flx4()).menu).toEqual(addMenu(flx4()));
  });
});

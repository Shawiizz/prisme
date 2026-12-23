import type { OfferPart, Schematic, SchematicNode } from '../../core/models/backend';
import {
  addMenu,
  buildView,
  nodeSubtitle,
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
  return [...found.sinks, ...found.sources, ...(found.control ? [found.control] : [])];
}

describe('the view of the schematic', () => {
  it('lays the nodes out from the left to the right', () => {
    expect(buildView(vinyl()).nodes.map((n) => n.id)).toEqual([
      'device:UMC:inputs',
      'prisme',
      'device:UMC:outputs',
    ]);
  });

  it('names the ports by what plays and takes there, as a card prints its channels', () => {
    const view = buildView(flx4());
    expect(portsOf(view, 'prisme').map((p) => p.label)).toEqual([
      'Deck A',
      'Deck B',
      'Master',
      'Headphones',
      'Controllers',
    ]);
    expect(portsOf(view, 'device:DDJ-FLX4:outputs').map((p) => p.label)).toEqual([
      'Outputs 1-2',
      'Outputs 3-4',
      'DDJ-FLX4',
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
    const label = (id: string) => portLabel(index.get(id)!.node, index.get(id)!.port);
    expect([label('in'), label('out')]).toEqual(['Input 3', 'Output 3']);
  });

  it('says what each card is under its name, and that it is unplugged when it is', () => {
    expect(nodeSubtitle(nodeOf(vinyl(), 'device:UMC:inputs'))).toBe('Sound card · inputs');
    expect(nodeSubtitle(nodeOf(vinyl(), 'device:UMC:outputs'))).toBe('Sound card · outputs');
    expect(nodeSubtitle(nodeOf(vinyl(true), 'device:UMC:inputs'))).toBe(
      'Sound card · inputs · unplugged',
    );
    const controller = nodeOf(flx4(), 'device:DDJ-FLX4:outputs');
    expect(nodeSubtitle(controller)).toBe('Controller and sound card');
    const speakers = cardSide('Speakers', 'outputs', [], { isDefault: true, icon: 'computer' });
    expect(nodeSubtitle(speakers)).toBe('Computer · default output');
    const pad = cardSide('Pad', 'control', [], { controller: controller.device!.controller });
    expect(nodeSubtitle(pad)).toBe('Controller');
    expect(nodeSubtitle(node('simulated', [], { kind: 'simulated' }))).toBe('To try');
    expect(nodeSubtitle(nodeOf(flx4(), 'prisme'))).toBeNull();
  });

  it('says on a card’s port what plays on it', () => {
    const view = buildView(vinyl());
    expect(view.nodes.find((n) => n.id === 'device:UMC:inputs')!.sources.map((p) => p.tag)).toEqual(
      ['Deck A', 'Deck B'],
    );
    expect(view.nodes.find((n) => n.id === 'device:UMC:outputs')!.sinks.map((p) => p.tag)).toEqual([
      'Deck A',
      'Deck B',
    ]);
    const prisme = view.nodes.find((n) => n.id === 'prisme')!;
    expect(prisme.sources.map((p) => p.tag)).toEqual([null, null, null]);
  });

  it('shows on a card’s output the level of what plays on it', () => {
    const outputs = buildView(vinyl()).nodes.find((n) => n.id === 'device:UMC:outputs')!;
    expect(outputs.sinks.map((p) => p.meter)).toEqual([
      { kind: 'deck', deck: 0 },
      { kind: 'deck', deck: 1 },
    ]);
    const card = buildView(flx4()).nodes.find((n) => n.id === 'device:DDJ-FLX4:outputs')!;
    expect(card.sinks.map((p) => p.meter)).toEqual([{ kind: 'master' }, null]);
  });

  it('colours a port by what its cable carries, and counts its cables', () => {
    const [master, headphones, control] = portsOf(buildView(flx4()), 'prisme').slice(2);
    expect([master.kind, headphones.kind, control.kind]).toEqual(['master', 'headphones', null]);
    expect([master.cables, control.cables]).toEqual([1, 0]);
  });

  it('puts the dots of sources on the right, of sinks on the left, and the control port of Prisme on the right', () => {
    const [prisme, card] = buildView(flx4()).nodes;
    expect(prisme.sources.map((p) => p.side)).toEqual(['right', 'right']);
    expect(card.sinks.map((p) => p.side)).toEqual(['left', 'left']);
    expect([prisme.control?.side, card.control?.side]).toEqual(['right', 'left']);
  });

  it('knows the deck at each end of its line, and what a reader of the screen is told', () => {
    const hub = buildView(vinyl()).nodes.find((n) => n.id === 'prisme')!;
    expect(hub.sinks.map((p) => p.deck)).toEqual([0, 1]);
    expect(hub.sources.map((p) => p.deck)).toEqual([0, 1, null]);
    expect(hub.sinks[0].description).toBe('Prisme: Deck A, cabled');
    expect(hub.sources[2].description).toBe('Prisme: Headphones, free');
    const away = buildView(vinyl(true)).nodes.find((n) => n.id === 'device:UMC:inputs')!;
    expect(away.ghost).toBe(true);
    expect(away.sources[0].description).toBe('UMC: Inputs 1-2, device away');
  });

  it('keeps every cable, the control cable too, with what cuts it', () => {
    expect(buildView(flx4()).cables.map((c) => [c.kind, c.cable !== null])).toEqual([
      ['master', true],
      ['headphones', true],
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
      others: [{ key: 'hdmi', name: 'HDMI' }],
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

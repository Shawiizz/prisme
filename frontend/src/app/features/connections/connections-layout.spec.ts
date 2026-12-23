import { buildView, NodeView } from './connections-model';
import {
  DESKTOP,
  TOUCH,
  cableMiddle,
  cablePath,
  dragged,
  placeNodes,
  portOffset,
  sizeOf,
  worldSize,
} from './connections-layout';
import { flx4, vinyl } from './connections-fixtures';

function nodeOf(view: ReturnType<typeof buildView>, id: string): NodeView {
  return view.nodes.find((n) => n.id === id)!;
}

describe('the size of a node', () => {
  it('is that of Prisme’s body, whoever mixes', () => {
    for (const found of [flx4(), vinyl()]) {
      const hub = nodeOf(buildView(found), 'prisme');
      expect(sizeOf(hub, DESKTOP)).toEqual({ width: 440, height: 2 + 44 + 200 });
      expect(sizeOf(hub, TOUCH).width).toBe(336);
    }
  });

  it('grows with the rows of Prisme’s outputs and the control row under them', () => {
    const hub = nodeOf(buildView(vinyl()), 'prisme');
    const many = { ...hub, sources: [...hub.sources, ...hub.sources, ...hub.sources] };
    expect(sizeOf(many, DESKTOP).height).toBe(2 + 44 + 2 * 8 + 9 * 46);
  });

  it('is that of a card: its rows, its control rows, its foot when it is away', () => {
    const view = buildView(flx4());
    // two pairs, the control head and its row
    expect(sizeOf(nodeOf(view, 'device:DDJ-FLX4:outputs'), DESKTOP)).toEqual({
      width: 300,
      height: 2 + 44 + 2 * 46 + 28 + 46,
    });
    const card = nodeOf(buildView(vinyl()), 'device:UMC:inputs');
    expect(sizeOf(card, DESKTOP).height).toBe(2 + 44 + 2 * 46);
    const away = nodeOf(buildView(vinyl(true)), 'device:UMC:inputs');
    expect(sizeOf(away, DESKTOP).height).toBe(2 + 44 + 2 * 46 + 49);
  });
});

describe('where a port lies', () => {
  const view = buildView(flx4());
  const hub = nodeOf(view, 'prisme');
  const card = nodeOf(view, 'device:DDJ-FLX4:outputs');

  it('is on the right edge for a source, below the head and the padding, a row each', () => {
    expect(portOffset(hub, 'prisme|master', DESKTOP)).toEqual({ x: 440, y: 1 + 44 + 8 + 23 });
    expect(portOffset(hub, 'prisme|headphones', DESKTOP)).toEqual({ x: 440, y: 1 + 44 + 8 + 69 });
  });

  it('is on the left edge for a sink', () => {
    expect(portOffset(card, 'device:DDJ-FLX4:outputs|pair0', DESKTOP)).toEqual({ x: 0, y: 68 });
    expect(portOffset(card, 'device:DDJ-FLX4:outputs|pair1', DESKTOP)).toEqual({ x: 0, y: 114 });
  });

  it('is level with the other end of a deck that runs through', () => {
    const decks = nodeOf(buildView(vinyl()), 'prisme');
    for (const deck of [0, 1]) {
      const into = portOffset(decks, `prisme|input${deck}`, DESKTOP)!;
      const out = portOffset(decks, `prisme|deck${deck}`, DESKTOP)!;
      expect([into.x, out.x]).toEqual([0, 440]);
      expect(into.y).toBe(out.y);
    }
  });

  it('is after the other rows and the control head for a control port, on its own side', () => {
    expect(portOffset(hub, 'prisme|control', DESKTOP)).toEqual({
      x: 440,
      y: 53 + 2 * 46 + 28 + 23,
    });
    expect(portOffset(card, 'device:DDJ-FLX4:outputs|control', DESKTOP)).toEqual({
      x: 0,
      y: 45 + 2 * 46 + 28 + 23,
    });
  });

  it('is a row taller on a phone', () => {
    expect(portOffset(card, 'device:DDJ-FLX4:outputs|pair1', TOUCH)?.y).toBe(45 + 52 + 26);
  });

  it('is nowhere on a node without it', () => {
    expect(portOffset(card, 'prisme|master', DESKTOP)).toBeNull();
  });
});

describe('a cable', () => {
  it('leaves to the right and arrives from the left, bending as far as the ports are apart', () => {
    expect(cablePath({ x: 100, y: 50 }, { x: 500, y: 80 })).toBe('M100 50 C280 50 320 80 500 80');
  });

  it('has its middle half way, however far it bends', () => {
    expect(cableMiddle({ x: 100, y: 50 }, { x: 500, y: 80 })).toEqual({ x: 300, y: 65 });
  });

  it('does not swing past its ports on a short run, and has room to turn where it goes back', () => {
    expect(cablePath({ x: 100, y: 50 }, { x: 140, y: 90 })).toBe('M100 50 C120 50 120 90 140 90');
    expect(cablePath({ x: 100, y: 50 }, { x: 80, y: 90 })).toBe('M100 50 C156 50 24 90 80 90');
  });
});

describe('the places of the nodes', () => {
  const window = { width: 1278, height: 665 };

  it('puts Prisme in the middle, what plays on its right, from as high as the canvas allows', () => {
    const view = buildView(flx4());
    const places = placeNodes(view.nodes, window, DESKTOP);
    expect(places['prisme']).toEqual({ x: 419, y: 150 });
    expect(places['device:DDJ-FLX4:outputs']).toEqual({ x: 938, y: 150 });
  });

  it('puts what comes in on the left, and stacks the nodes of a column', () => {
    const view = buildView(vinyl(true));
    const places = placeNodes(view.nodes, window, DESKTOP);
    expect(places['device:UMC:inputs']).toEqual({ x: 40, y: 150 });
    expect(places['prisme']).toEqual({ x: 419, y: 150 });
    expect(places['device:UMC:outputs']).toEqual({ x: 938, y: 150 });
    const both = buildView({
      ...flx4(),
      nodes: [...flx4().nodes, { ...flx4().nodes[1], id: 'second' }],
    });
    const stacked = placeNodes(both.nodes, { width: 1278, height: 1200 }, DESKTOP);
    expect(stacked['second'].y).toBe(150 + 212 + 32);
  });

  it('starts nearer the top as the canvas is low, never above a margin', () => {
    const view = buildView(flx4());
    expect(placeNodes(view.nodes, { width: 1278, height: 400 }, DESKTOP)['prisme'].y).toBe(77);
    expect(placeNodes(view.nodes, { width: 1278, height: 200 }, DESKTOP)['prisme'].y).toBe(20);
  });

  it('packs the nodes to the left on a phone, the three columns within its width', () => {
    const phone = { width: 904, height: 359 };
    const places = placeNodes(buildView(flx4()).nodes, phone, TOUCH);
    expect(places['prisme']).toEqual({ x: 14, y: 16 });
    expect(places['device:DDJ-FLX4:outputs']).toEqual({ x: 904 - 14 - 224, y: 16 });
    const { nodes } = buildView(vinyl());
    const wide = placeNodes(nodes, phone, TOUCH);
    expect(wide['device:UMC:inputs']).toEqual({ x: 14, y: 16 });
    expect(wide['prisme']).toEqual({ x: 14 + 224 + 34, y: 16 });
    expect(wide['device:UMC:outputs'].x).toBe(904 - 14 - 224);
    expect(worldSize(nodes, wide, phone, TOUCH).width).toBe(904);
  });

  it('keeps the columns apart on a canvas too narrow for them', () => {
    const view = buildView(vinyl());
    const places = placeNodes(view.nodes, { width: 700, height: 665 }, DESKTOP);
    expect(places['prisme'].x).toBe(40 + 300 + 78);
    expect(places['device:UMC:outputs'].x).toBe(418 + 440 + 78);
  });

  it('leaves where the DJ put a node as it is, the others where they were', () => {
    const found = flx4();
    const view = buildView({
      ...found,
      nodes: found.nodes.map((n) =>
        n.id === 'prisme' ? { ...n, position: { x: 12.5, y: 7 } } : n,
      ),
    });
    const places = placeNodes(view.nodes, window, DESKTOP);
    expect(places['prisme']).toEqual({ x: 12.5, y: 7 });
    expect(places['device:DDJ-FLX4:outputs']).toEqual({ x: 938, y: 150 });
  });

  it('makes the canvas as large as the nodes and a margin, or the window', () => {
    const view = buildView(flx4());
    const places = placeNodes(view.nodes, window, DESKTOP);
    expect(worldSize(view.nodes, places, window, DESKTOP)).toEqual(window);
    const far = { ...places, prisme: { x: 1200, y: 600 } };
    expect(worldSize(view.nodes, far, window, DESKTOP)).toEqual({
      width: 1200 + 440 + 40,
      height: 600 + 246 + 40,
    });
  });
});

describe('a node dragged', () => {
  it('follows the pointer from where it was pressed, on whole pixels', () => {
    expect(dragged({ x: 100, y: 100 }, { x: 10, y: 10 }, { x: 30.4, y: 5 })).toEqual({
      x: 120,
      y: 95,
    });
  });

  it('stays on the canvas', () => {
    expect(dragged({ x: 10, y: 10 }, { x: 50, y: 50 }, { x: 0, y: 0 })).toEqual({ x: 0, y: 0 });
  });
});

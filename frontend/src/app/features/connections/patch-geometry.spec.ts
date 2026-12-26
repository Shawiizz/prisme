import {
  DESKTOP,
  TOUCH,
  cablePath,
  dotOf,
  halfOf,
  halved,
  placeNodes,
  sizeOf,
  throughPath,
  worldOf,
} from './patch-geometry';
import { viewOf } from './patch';
import { PLUGGED, schematic } from './patch-fixtures';

const { nodes } = viewOf(schematic(PLUGGED));
const [flx4, prisme, speakers, computer] = nodes;
const m = DESKTOP;

describe('the geometry of the connections', () => {
  it('has a row for each port, those that take and those that play side by side on Prisme', () => {
    expect(sizeOf(flx4, m)).toEqual({ width: m.card, height: m.head + 4 * m.row });
    expect(sizeOf(prisme, m)).toEqual({ width: m.hub, height: m.head + 6 * m.row });
    const away = { ...speakers, ghost: true };
    expect(sizeOf(away, m).height).toBe(m.head + 2 * m.row + m.foot);
    const toCable = { ...flx4, cables: true };
    expect(sizeOf(toCable, m).height).toBe(m.head + 4 * m.row + m.foot);
  });

  it('has the dots on the edges, in the middle of their rows', () => {
    expect(dotOf(prisme, 'deckB', m)).toEqual({ x: 0, y: m.head + 1.5 * m.row });
    expect(dotOf(prisme, 'aloneB', m)).toEqual({ x: m.hub, y: m.head + 1.5 * m.row });
    expect(dotOf(prisme, 'phones', m)).toBeNull();
  });

  it('puts Prisme in the middle, and no column further than a cable reads well', () => {
    const viewport = { width: 1920, height: 900 };
    const places = placeNodes(nodes, viewport, m);
    expect(places['prisme'].x + m.hub / 2).toBe(viewport.width / 2);
    const gap = places['prisme'].x - places['flx4:inputs'].x - m.card;
    expect(gap).toBe(m.gap[1]);
    expect(places['flx4:outputs'].x - places['prisme'].x - m.hub).toBe(gap);
    const below = places['flx4:outputs'].y + sizeOf(speakers, m).height + m.stack;
    expect(places['computer:outputs']).toEqual({ x: places['flx4:outputs'].x, y: below });
    // the columns from one line: a cable between two first ports runs straight
    expect(new Set(['flx4:inputs', 'prisme', 'flx4:outputs'].map((id) => places[id].y)).size).toBe(
      1,
    );
  });

  it('keeps the columns apart on a window too small, which then scrolls', () => {
    const viewport = { width: 700, height: 300 };
    const places = placeNodes(nodes, viewport, m);
    expect(places['flx4:inputs'].x).toBe(m.margin);
    expect(places['prisme'].x).toBe(m.margin + m.card + m.gap[0]);
    expect(places['prisme'].y).toBe(m.margin);
    const world = worldOf(nodes, places, viewport, m);
    expect(world.width).toBe(places['computer:outputs'].x + m.card + m.margin);
    const bottom = places['computer:outputs'].y + sizeOf(computer, m).height;
    const lowest = Math.max(bottom, places['prisme'].y + sizeOf(prisme, m).height);
    expect(world.height).toBe(lowest + m.margin);
  });

  it('has the three columns within the width of a phone', () => {
    const viewport = { width: 904, height: 360 };
    const world = worldOf(nodes, placeNodes(nodes, viewport, TOUCH), viewport, TOUCH);
    expect(world.width).toBe(viewport.width);
  });

  it('has each half of the columns within a phone upright, cables between them', () => {
    for (const width of [360, 412]) {
      const [viewport, narrow] = [{ width, height: 760 }, halved(TOUCH, width)];
      for (const half of ['in', 'out'] as const) {
        const own = halfOf(nodes, half);
        const places = placeNodes(own, viewport, narrow, half);
        expect(worldOf(own, places, viewport, narrow).width).toBe(width);
        const hub = own.find((n) => n.kind === 'prisme')!;
        expect(half === 'in' ? hub.sources : hub.sinks).toEqual([]);
        const card = half === 'in' ? 'flx4:inputs' : 'flx4:outputs';
        const [left, right] = half === 'in' ? [card, 'prisme'] : ['prisme', card];
        const end = places[left].x + (half === 'in' ? narrow.card : narrow.hub);
        expect(places[right].x - end).toBeGreaterThanOrEqual(narrow.gap[0]);
      }
    }
  });

  it('leaves a node where the DJ put it', () => {
    const moved = nodes.map((n) => (n === speakers ? { ...n, position: { x: 5, y: 6 } } : n));
    const places = placeNodes(moved, { width: 1440, height: 800 }, m);
    expect(places['flx4:outputs']).toEqual({ x: 5, y: 6 });
  });

  it('draws a cable that leaves to the right and arrives from the left', () => {
    expect(cablePath({ x: 0, y: 0 }, { x: 200, y: 50 })).toBe('M0 0 C90 0 110 50 200 50');
    expect(cablePath({ x: 200, y: 0 }, { x: 0, y: 50 })).toBe('M200 0 C290 0 -90 50 0 50');
  });

  it('passes under Prisme with a cable from an input straight to an output', () => {
    const at = { x: 400, y: 100 };
    const { path, middle } = throughPath({ x: 200, y: 150 }, { x: 900, y: 300 }, at, {
      width: 300,
      height: 200,
    });
    expect(middle).toEqual({ x: 550, y: 328 });
    expect(path).toBe('M200 150 C290 150 310 328 400 328 L700 328 C790 328 810 300 900 300');
  });
});

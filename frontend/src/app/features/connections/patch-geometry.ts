import type { NodeView } from './patch';

export interface Point {
  x: number;
  y: number;
}

export interface Size {
  width: number;
  height: number;
}

/**
 * The geometry of the nodes, which the styles take from here: where the dot of a port lies is
 * known from the place of its node and its row, so that the cables are drawn without measuring.
 */
export interface Metrics {
  head: number;
  /** A row holding a port, or two on either edge of Prisme. */
  row: number;
  /** The key of a port, centred on its dot. */
  port: number;
  /** The foot of a node with a key of its own: to forget it, or to cable it. */
  foot: number;
  card: number;
  hub: number;
  margin: number;
  /** Between two columns, at least and at most. */
  gap: readonly [number, number];
  /** Between two nodes of a column. */
  stack: number;
}

export const DESKTOP: Metrics = {
  head: 52,
  row: 44,
  port: 28,
  foot: 48,
  card: 264,
  hub: 404,
  margin: 32,
  gap: [72, 260],
  stack: 24,
};

/** On a phone: rows and ports a finger can hit, the three columns within its width. */
export const TOUCH: Metrics = {
  head: 48,
  row: 52,
  port: 44,
  foot: 52,
  card: 216,
  hub: 336,
  margin: 14,
  gap: [38, 160],
  stack: 18,
};

/** The least width that shows the three columns at once: under it, two pages, each a half of them. */
export const HALVES_UNDER = 600;
/** The width of Prisme on a page of half the columns: its ports on one edge alone. */
const HALF_HUB = 132;

/** `m` on a page `width` wide of half the columns: the cards take what Prisme and the cables
 * leave. */
export function halved(m: Metrics, width: number): Metrics {
  const least = 40;
  const card = Math.min(m.card, width - 2 * m.margin - HALF_HUB - least);
  return { ...m, card, hub: HALF_HUB, gap: [least, m.gap[1]] };
}

/** What a page of half the columns shows of `nodes`: what comes in and where Prisme takes it, or
 * what Prisme gives and what plays it. A card stays in its column, wherever it was put on a wide
 * screen. */
export function halfOf(nodes: readonly NodeView[], half: Half): NodeView[] {
  const column = half === 'in' ? 'left' : 'right';
  return nodes
    .filter((n) => n.column === 'center' || n.column === column)
    .map((n) => ({
      ...n,
      position: null,
      sinks: n.kind === 'prisme' && half === 'out' ? [] : n.sinks,
      sources: n.kind === 'prisme' && half === 'in' ? [] : n.sources,
    }));
}

export type Half = 'in' | 'out';

export function sizeOf(node: NodeView, m: Metrics): Size {
  const rows = Math.max(node.sinks.length, node.sources.length) * m.row;
  return {
    width: node.kind === 'prisme' ? m.hub : m.card,
    height: m.head + rows + (node.ghost || node.cables ? m.foot : 0),
  };
}

/** Where the dot of `port` lies from the top left corner of `node`; `null` for one it has not. */
export function dotOf(node: NodeView, port: string, m: Metrics): Point | null {
  const y = (row: number) => m.head + (row + 0.5) * m.row;
  const sink = node.sinks.findIndex((p) => p.id === port);
  if (sink >= 0) return { x: 0, y: y(sink) };
  const source = node.sources.findIndex((p) => p.id === port);
  return source < 0 ? null : { x: sizeOf(node, m).width, y: y(source) };
}

/** The cable from a source at `from` to a sink at `to`: it leaves to the right and arrives from
 * the left. One that goes back has room to turn. */
export function cablePath(from: Point, to: Point): string {
  const run = to.x - from.x;
  const reach = run > 0 ? Math.max(run * 0.45, Math.min(48, run / 2)) : Math.max(56, -run * 0.45);
  return `M${from.x} ${from.y} C${from.x + reach} ${from.y} ${to.x - reach} ${to.y} ${to.x} ${to.y}`;
}

/** How far under Prisme a cable passes. */
const UNDER = 28;

/** The cable from an input at `from` straight to an output at `to`, under Prisme, which lies `at`
 * and is `size`; and its middle. */
export function throughPath(from: Point, to: Point, at: Point, size: Size) {
  const y = at.y + size.height + UNDER;
  const [into, out] = [
    { x: at.x, y },
    { x: at.x + size.width, y },
  ];
  const path = `${cablePath(from, into)} L${out.x} ${y} ${cablePath(out, to).replace(/^M\S+ \S+ /, '')}`;
  return { path, middle: { x: at.x + size.width / 2, y } };
}

/** Where each node lies when the DJ has not put it elsewhere: Prisme in the middle, what comes in
 * on its left, what plays on its right, the tallest column in the middle of the height there is and
 * the others from its top: the first ports face each other. On a page of half of them (`half`),
 * the two columns there are. */
export function placeNodes(
  nodes: readonly NodeView[],
  viewport: Size,
  m: Metrics,
  half: Half | null = null,
): Record<string, Point> {
  const [least, most] = m.gap;
  const room = viewport.width - 2 * m.margin - 2 * m.card - m.hub;
  const gap = Math.min(most, Math.max(least, room / 2));
  const width = 2 * m.card + m.hub + 2 * gap;
  const left = Math.max(m.margin, Math.round((viewport.width - width) / 2));
  const x = { left, center: left + m.card + gap, right: left + m.card + m.hub + 2 * gap };
  const stacked = (own: readonly NodeView[]) =>
    own.reduce((sum, n) => sum + sizeOf(n, m).height + m.stack, -m.stack);
  if (half !== null) {
    const first = half === 'in' ? m.card : m.hub;
    const apart = viewport.width - 2 * m.margin - m.card - m.hub;
    const second = m.margin + first + Math.max(least, apart);
    Object.assign(
      x,
      half === 'in' ? { left: m.margin, center: second } : { center: m.margin, right: second },
    );
  }
  const columns = Object.keys(x) as (keyof typeof x)[];
  const tallest = Math.max(
    ...columns.map((column) => stacked(nodes.filter((n) => n.column === column))),
  );
  const top = Math.max(m.margin, Math.round((viewport.height - tallest) / 2));
  const places: Record<string, Point> = {};
  for (const column of columns) {
    const own = nodes.filter((n) => n.column === column);
    let y = top;
    for (const node of own) {
      places[node.id] = node.position ?? { x: Math.round(x[column]), y };
      y += sizeOf(node, m).height + m.stack;
    }
  }
  return places;
}

/** The size of the canvas: the nodes and a margin, at least what is seen of it. */
export function worldOf(
  nodes: readonly NodeView[],
  places: Readonly<Record<string, Point>>,
  viewport: Size,
  m: Metrics,
): Size {
  const ends = nodes.map((node) => {
    const { width, height } = sizeOf(node, m);
    return { x: places[node.id].x + width, y: places[node.id].y + height };
  });
  return {
    width: Math.max(viewport.width, ...ends.map((end) => end.x + m.margin)),
    height: Math.max(viewport.height, ...ends.map((end) => end.y + m.margin)),
  };
}

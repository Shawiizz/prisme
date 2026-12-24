import type { NodeView } from './connections-model';

export interface Point {
  x: number;
  y: number;
}

export interface Size {
  width: number;
  height: number;
}

/**
 * The geometry of the nodes, which the styles take from here: a cable is drawn from where a
 * port's dot lies, known from the node's place and its rows without measuring anything.
 */
export interface Metrics {
  border: number;
  head: number;
  /** A row holding a port. */
  slot: number;
  /** The key of a port, centred on its dot. */
  port: number;
  /** Over and under the rows of a column of Prisme. */
  pad: number;
  /** The foot of a card unplugged. */
  foot: number;
  /** Cards, and Prisme. */
  card: number;
  hub: number;
  /** The width of what comes into Prisme and of what plays from it, either side of its mixer. */
  ins: number;
  outs: number;
  /** Prisme is in the middle of the canvas, else next to the column on its left. */
  centred: boolean;
  /** Between the edge of the canvas and a column. */
  margin: number;
  /** Between two columns. */
  gap: number;
  /** Between two nodes of a column. */
  stack: number;
  /** How far from the top the nodes start, at most: less as the canvas is low. */
  top: number;
}

export const DESKTOP: Metrics = {
  border: 1,
  head: 44,
  slot: 46,
  port: 28,
  pad: 8,
  foot: 49,
  card: 300,
  hub: 440,
  ins: 144,
  outs: 132,
  centred: true,
  margin: 40,
  gap: 78,
  stack: 32,
  top: 150,
};

/** On a phone: rows and ports a finger can hit, the three columns within its width. */
export const TOUCH: Metrics = {
  ...DESKTOP,
  slot: 52,
  port: 44,
  card: 224,
  hub: 336,
  ins: 116,
  outs: 116,
  centred: false,
  margin: 14,
  gap: 34,
  stack: 24,
  top: 16,
};

/** The rows of Prisme's mixer: the level of each deck and the crossfader, then its name where no
 * port says it; none while the decks run through to outputs of their own. */
function mixerRows({ left, right }: NodeView): number {
  if (right.some((p) => p.deck !== null)) return 0;
  const decks = left.filter((p) => p.deck !== null).length;
  return decks + (left.some((p) => p.flow === 'mixer') ? 1 : 2);
}

export function sizeOf(node: NodeView, m: Metrics): Size {
  const frame = 2 * m.border + m.head;
  if (node.kind === 'prisme') {
    // what comes in, the mixer and what plays, side by side
    const rows = Math.max(node.left.length, node.right.length, mixerRows(node));
    return { width: m.hub, height: frame + 2 * m.pad + rows * m.slot };
  }
  const rows = (node.left.length + node.right.length) * m.slot;
  return { width: m.card, height: frame + rows + (node.ghost ? m.foot : 0) };
}

/** Where the dot of `portId` lies from the top left corner of `node`, on the edge it is of;
 * `null` for a port the node does not have. */
export function portOffset(node: NodeView, portId: string, m: Metrics): Point | null {
  const top = m.border + m.head + (node.kind === 'prisme' ? m.pad : 0) + m.slot / 2;
  const leftAt = node.left.findIndex((p) => p.id === portId);
  if (leftAt >= 0) return { x: 0, y: top + leftAt * m.slot };
  const rightAt = node.right.findIndex((p) => p.id === portId);
  return rightAt < 0 ? null : { x: sizeOf(node, m).width, y: top + rightAt * m.slot };
}

/** The middle of the cable from `from` to `to` (see [cablePath]), which bends as much either side. */
export function cableMiddle(from: Point, to: Point): Point {
  return { x: (from.x + to.x) / 2, y: (from.y + to.y) / 2 };
}

/** The cable from a source at `from` to a sink at `to`: it leaves to the right, arrives from the
 * left, and bends as far as the ports are apart. One that goes back has room to turn. */
export function cablePath(from: Point, to: Point): string {
  const run = to.x - from.x;
  const reach = run > 0 ? Math.max(run * 0.45, Math.min(56, run / 2)) : Math.max(56, -run * 0.45);
  const { x: x1, y: y1 } = from;
  const { x: x2, y: y2 } = to;
  return `M${x1} ${y1} C${x1 + reach} ${y1} ${x2 - reach} ${y2} ${x2} ${y2}`;
}

/** Where each node lies when the DJ has not put it elsewhere: Prisme in the middle, what comes in
 * in a column on its left, what plays in a column on its right, each from the top down, the
 * whole as high as the canvas allows. The place the DJ gave a node is its own. */
export function placeNodes(
  nodes: readonly NodeView[],
  viewport: Size,
  m: Metrics,
): Record<string, Point> {
  const columns = {
    left: nodes.filter((n) => n.column === 'left'),
    center: nodes.filter((n) => n.column === 'center'),
    right: nodes.filter((n) => n.column === 'right'),
  };
  const sizes = new Map(nodes.map((n) => [n.id, sizeOf(n, m)] as const));
  const heights = Object.values(columns).map(
    (column) =>
      column.reduce((sum, n) => sum + sizes.get(n.id)!.height, 0) +
      Math.max(0, column.length - 1) * m.stack,
  );
  const tallest = Math.max(0, ...heights);
  const top = Math.round(Math.min(m.top, Math.max(m.margin / 2, (viewport.height - tallest) / 2)));
  const widest = (column: readonly NodeView[]) =>
    Math.max(0, ...column.map((n) => sizes.get(n.id)!.width));

  // the left column is the invitation to add an input's, where a screen has room for it
  const left = columns.left.length > 0 ? widest(columns.left) : m.centred ? m.card : 0;
  const leftEdge = left > 0 ? m.margin + left + m.gap : m.margin;
  const hubWidth = widest(columns.center);
  const hubX = m.centred
    ? Math.max(Math.round((viewport.width - hubWidth) / 2), leftEdge)
    : leftEdge;
  const rightX = Math.max(
    viewport.width - m.margin - widest(columns.right),
    hubX + hubWidth + m.gap,
  );
  const columnX = { left: m.margin, center: hubX, right: rightX };

  const places: Record<string, Point> = {};
  for (const [name, column] of Object.entries(columns) as [keyof typeof columns, NodeView[]][]) {
    let y = top;
    for (const node of column) {
      places[node.id] = node.position ?? { x: columnX[name], y };
      y += sizes.get(node.id)!.height + m.stack;
    }
  }
  return places;
}

/** The size of the canvas: the nodes and a margin, at least the window. */
export function worldSize(
  nodes: readonly NodeView[],
  places: Readonly<Record<string, Point>>,
  viewport: Size,
  m: Metrics,
): Size {
  let right = 0;
  let bottom = 0;
  for (const node of nodes) {
    const at = places[node.id];
    const size = sizeOf(node, m);
    right = Math.max(right, at.x + size.width);
    bottom = Math.max(bottom, at.y + size.height);
  }
  return {
    width: Math.max(viewport.width, right + m.margin),
    height: Math.max(viewport.height, bottom + m.margin),
  };
}

/** A node dragged by `pointer` from where it was pressed at `start`, itself at `from`: kept
 * on the canvas, on whole pixels. */
export function dragged(from: Point, start: Point, pointer: Point): Point {
  return {
    x: Math.max(0, Math.round(from.x + pointer.x - start.x)),
    y: Math.max(0, Math.round(from.y + pointer.y - start.y)),
  };
}

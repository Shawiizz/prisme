import { partsOfLanes } from './stem-parts';
import { Envelopes } from './wave-bands';
import type { Palette } from './palette';
import type { StemPart } from '../core/models/backend';
import type { Waveform } from '../core/models/engine';

/** What a waveform shows of a separated track: the levels of each part along it, a row per
 * part in the order of `partsOfLanes`, and which parts are muted. */
export interface StemWave {
  rows: readonly Uint8Array[];
  muted: readonly boolean[];
}

/** Whether `a` and `b` draw alike: the same levels, the same parts muted. */
export function sameStemWave(a: StemWave | null, b: StemWave | null): boolean {
  if (!a || !b) return a === b;
  return a.rows === b.rows && a.muted.every((muted, i) => muted === b.muted[i]);
}

/** The radius (px at the ratio of 1) each part's envelope is smoothed over: the bass a swell,
 * the drums keep their hits. */
const SMOOTHING: Record<StemPart, number> = {
  vocals: 0.4,
  drums: 0,
  bass: 0.7,
  melody: 0.4,
  instrumental: 0.4,
};

/** The parts from the bottom of a stack to its top: the bass the body, the vocals the crest. */
const STACK_ORDER: readonly StemPart[] = ['bass', 'drums', 'melody', 'instrumental', 'vocals'];

/** The shares (0 to 1) of the full height of the layers of a slice of `height` (0 to 255), from
 * the outermost, whose `levels` are those of the parts: the outermost holds them all, so it
 * is the slice's outline, each inside it holds one part less, in the power each adds. */
export function stemShares(
  height: number,
  levels: ArrayLike<number>,
  out: Float32Array | number[],
): Float32Array | number[] {
  const n = levels.length;
  let total = 0;
  for (let r = 0; r < n; r++) total += levels[r] * levels[r];
  const full = height / 255;
  let held = total;
  for (let layer = 0; layer < n; layer++) {
    out[layer] = total === 0 ? 0 : full * Math.sqrt(held / total);
    held -= levels[n - 1 - layer] ** 2;
  }
  return out;
}

/**
 * The silhouettes of a separated track's parts: the track's own outline behind, each part
 * having its own ring of the power it adds to the layers inside it, the vocals at the core; or
 * the parts stacked on a line, each as high as its ring is wide. A muted part keeps its place
 * in `muted` grey.
 */
export class StemEnvelopes extends Envelopes {
  private readonly parts: readonly StemPart[];
  private readonly levels: Float32Array;
  private readonly shares: Float32Array;
  /** The parts of the stack, bottom first, as indexes of `parts`. */
  private readonly stacked: readonly number[];

  constructor(
    columns: number,
    pad: number,
    private readonly wave: StemWave,
  ) {
    super(
      columns,
      pad,
      [...partsOfLanes(wave.rows.length)].reverse().map((p) => SMOOTHING[p]),
    );
    this.parts = partsOfLanes(wave.rows.length);
    this.levels = new Float32Array(this.parts.length);
    this.shares = new Float32Array(this.parts.length);
    this.stacked = STACK_ORDER.filter((p) => this.parts.includes(p)).map((p) =>
      this.parts.indexOf(p),
    );
  }

  protected override thickness(i: number, out: Float32Array) {
    const count = this.parts.length;
    this.stacked.forEach((part, k) => {
      const layer = count - 1 - part;
      const inside = layer + 1 < count ? this.layers[layer + 1][i] : 0;
      out[k] = Math.max(this.layers[layer][i] - inside, 0);
    });
  }

  /** The slice `i` of `w` falls under `column`. */
  addSlice(column: number, w: Waveform, i: number) {
    const rows = this.wave.rows;
    const at = Math.floor((i * rows[0].length) / w.slices);
    for (let r = 0; r < rows.length; r++) this.levels[r] = rows[r][at] ?? 0;
    this.put(column, stemShares(w.height[i], this.levels, this.shares));
  }

  draw(
    ctx: Parameters<Envelopes['drawLayers']>[0],
    colours: Pick<Palette, 'stems' | 'line2'>,
    x0: number,
    mid: number,
    reach: number,
    scale = 1,
  ) {
    const layers = this.parts
      .map((part, r) => (this.wave.muted[r] ? colours.line2 : colours.stems[part]))
      .reverse();
    this.drawLayers(ctx, layers, x0, mid, reach, scale);
  }

  /** The parts stacked on the line `baseline`: the bass at the bottom, the vocals at the top. */
  drawStack(
    ctx: Parameters<Envelopes['drawStacked']>[0],
    colours: Pick<Palette, 'stems' | 'line2'>,
    x0: number,
    baseline: number,
    height: number,
    scale = 1,
  ) {
    const layers = this.stacked.map((part) =>
      this.wave.muted[part] ? colours.line2 : colours.stems[this.parts[part]],
    );
    this.drawStacked(ctx, layers, x0, baseline, height, scale);
  }
}

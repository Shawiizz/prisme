import { partsOfLanes } from './stem-parts';
import { Envelopes } from './wave-bands';
import type { Palette } from './palette';
import type { StemPart } from '../core/models/backend';
import type { Waveform } from '../core/models/engine';

/** What a waveform shows of a separated track: the levels of each part along it, a row per
 * part in the order of `partsOfLanes`, where they are read (`covered`, a byte per slice; none:
 * everywhere: the rest of the track keeps the bands), and the revision of the rows, which are
 * filled in place as the track is separated. */
export interface StemWave {
  rows: readonly Uint8Array[];
  covered: Uint8Array | null;
  revision: number;
}

/** Whether `a` and `b` draw alike: the same levels. */
export function sameStemWave(a: StemWave | null, b: StemWave | null): boolean {
  if (!a || !b) return a === b;
  return a.rows === b.rows && a.revision === b.revision;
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

/** The power a part's level is drawn to: the drums' hits and the bass hold more of a slice than
 * they weigh in the picture, and must not drown the parts that play softly. */
const LEVEL_CURVE = 0.6;
/** How far a column is its slices' highest rather than their mean, for the parts: their
 * envelopes are smooth, the drums' hits would make a comb of a whole track's strip. */
const PEAK = 0.3;
/** The share of the height left of a separated track with every part muted: a line. */
const SILENCE = 0.004;

/** The shares (0 to 1) of the full height of the layers of a slice of `height` (0 to 255), from
 * the outermost, whose `levels` are those of the parts: the outermost holds them all, so it
 * is the slice's outline, each inside it holds one part less, in the weight each has of the
 * whole (`LEVEL_CURVE`). */
export function stemShares(
  height: number,
  levels: ArrayLike<number>,
  out: Float32Array | number[],
): Float32Array | number[] {
  const n = levels.length;
  const weight = (r: number) => (levels[r] / 255) ** LEVEL_CURVE;
  let total = 0;
  for (let r = 0; r < n; r++) total += weight(r);
  const full = height / 255;
  let held = total;
  for (let layer = 0; layer < n; layer++) {
    out[layer] = total === 0 ? 0 : full * Math.max(held / total, 0);
    held -= weight(n - 1 - layer);
  }
  return out;
}

/**
 * The silhouettes of a separated track's parts: the track's own outline behind, each part
 * having its own ring of the power it adds to the layers inside it, the vocals at the core; or
 * the parts stacked on a line, each as high as its ring is wide. Of each part only the share
 * `heard` is drawn (0 once muted): the others close in on the place it leaves.
 */
export class StemEnvelopes extends Envelopes {
  private readonly parts: readonly StemPart[];
  private readonly levels: Float32Array;
  private readonly shares: Float32Array;
  /** Per column, the slices seen and those of them that are separated. */
  private readonly seen: Uint16Array;
  private readonly separated: Uint16Array;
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
    this.seen = new Uint16Array(columns + 2 * pad);
    this.separated = new Uint16Array(columns + 2 * pad);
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

  /** The slice `i` of `w` falls under `column`; where it is not separated, it adds nothing. */
  addSlice(column: number, w: Waveform, i: number) {
    const { rows, covered } = this.wave;
    const at = Math.floor((i * rows[0].length) / w.slices);
    const read = covered === null || covered[at] === 1;
    for (let r = 0; r < rows.length; r++) this.levels[r] = read ? (rows[r][at] ?? 0) : 0;
    this.put(column, stemShares(w.height[i], this.levels, this.shares));
    const index = column + this.pad;
    if (index >= 0 && index < this.seen.length) {
      this.seen[index]++;
      if (read) this.separated[index]++;
    }
  }

  override settle(ratio: number, pxPerSlice: number, peaky = PEAK) {
    super.settle(ratio, pxPerSlice, peaky);
  }

  /** The share of the slices under each column (from `-pad`) that are separated: whole for a
   * track separated all along. */
  coverage(): Float32Array {
    return Float32Array.from(this.seen, (seen, i) => (seen === 0 ? 1 : this.separated[i] / seen));
  }

  draw(
    ctx: Parameters<Envelopes['drawLayers']>[0],
    colours: Pick<Palette, 'stems' | 'line2'>,
    x0: number,
    mid: number,
    reach: number,
    heard: readonly number[],
    scale = 1,
  ) {
    if (!heard.some((share) => share > 0)) {
      const line = this.layers[0].map((share) => (share > 0 ? SILENCE : 0));
      this.drawLayers(ctx, [colours.line2], x0, mid, reach, scale, [line]);
      return;
    }
    const layers = this.closedIn(heard);
    const drawn = this.parts.map((_, r) => r).filter((r) => heard[r] > 0);
    drawn.reverse();
    this.drawLayers(
      ctx,
      drawn.map((r) => colours.stems[this.parts[r]]),
      x0,
      mid,
      reach,
      scale,
      drawn.map((r) => layers[layers.length - 1 - r]),
    );
  }

  /** The layers with only the share `heard` of each part's ring, those around it closer in. */
  private closedIn(heard: readonly number[]): readonly Float32Array[] {
    if (heard.every((share) => share === 1)) return this.layers;
    const count = this.layers.length;
    const closed: Float32Array[] = Array(count);
    for (let layer = count - 1; layer >= 0; layer--) {
      const share = heard[count - 1 - layer];
      const [own, within, inside] = [this.layers[layer], this.layers[layer + 1], closed[layer + 1]];
      closed[layer] = own.map((at, i) =>
        within ? Math.max((at - within[i]) * share + inside[i], 0) : at * share,
      );
    }
    return closed;
  }

  /** The parts stacked on the line `baseline`: the bass at the bottom, the vocals at the top. */
  drawStack(
    ctx: Parameters<Envelopes['drawStacked']>[0],
    colours: Pick<Palette, 'stems' | 'line2'>,
    x0: number,
    baseline: number,
    height: number,
    heard: readonly number[],
    scale = 1,
  ) {
    const kept = this.stacked.map((part) => heard[part]);
    const layers = this.stacked.map((part) => colours.stems[this.parts[part]]);
    if (kept.every((share) => share === 0)) {
      // nothing heard: the line of the bottom
      this.drawStacked(ctx, layers.fill(colours.line2), x0, baseline, height, 0);
      return;
    }
    this.drawStacked(ctx, layers, x0, baseline, height, scale, kept);
  }
}

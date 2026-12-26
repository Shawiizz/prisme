import type { Waveform } from '../core/models/engine';
import type { Palette } from './palette';

/** The green of a slice whose mid band is the strongest (see the backend's envelope): its full
 * scale is this, not 255. */
export const MID_FULL = 230;
/** The backend's loudness grows as the amplitude to this power, its energy counting the low
 * band twice: a band's share of a slice's height is worked back from them. */
const LOUDNESS_EXPONENT = 0.6;
const LOW_WEIGHT = 2;
/** What each band reaches of the slice's height when it is as strong as the strongest: the
 * bass the outermost, the mids inside it, the highs at the core. */
const GAIN = { low: 1, mid: 0.58, high: 0.58 };
/** A band stays this much of the band outside it, so that they nest even where all three are
 * about as strong (a slice that stands for many, in an overview); an outer band counts once its
 * balance reaches `NESTS_FROM`, a bass-less slice's mids and highs being free. */
const NESTED = 0.85;
const NESTS_FROM = 0.4;
/** The power each band's balance is drawn to: the mids and the highs fall away faster, so
 * that they stay inside the bass. */
const CURVE = { low: 0.6, mid: 0.9, high: 0.9 };
/** How far a column is its slices' highest rather than their mean: the peaks of the kicks stay
 * sharp. A column of many slices (a long view) leans on their mean, or every column would show
 * the highest hit of its second and the track would read as a block. */
export const PEAK = 0.6;
export const PEAK_FALLS_PER_SLICES = 4;
/** The same for a whole track's overview, drawn the same wherever it is: the mean of its
 * slices, with only a trace of their highest. */
export const OVERVIEW_PEAK = 0.1;
/** The radius (px at the ratio of 1) the envelope of each band is smoothed over, before and
 * after: the bass a swell, the highs keep their transients. */
const SMOOTHING = { low: 0.7, mid: 0.4, high: 0 };
/** What each band adds to a stack, of the share it holds: the bass the body, the mids over it,
 * the highs a thin crest. */
const STACKED = { low: 1, mid: 0.9, high: 0.6 };

/** A slice's three bands as shares (0 to 1) of the full height: its `height` (0 to 255) and
 * the balance of its colour. The backend's colour is each band against the strongest, so the
 * bands are worked back to their level with the slice's loudness before being drawn alike. */
export function bandShares(
  height: number,
  red: number,
  green: number,
  blue: number,
  out: Float32Array | number[] = [0, 0, 0],
): Float32Array | number[] {
  const low = red / 255;
  const mid = Math.min(green / MID_FULL, 1);
  const high = blue / 255;
  const energy = LOW_WEIGHT * low * low + mid * mid + high * high;
  const full = height / 255;
  if (energy === 0 || full === 0) {
    out[0] = out[1] = out[2] = 0;
    return out;
  }
  const level = full * (LOW_WEIGHT / energy) ** (LOUDNESS_EXPONENT / 2);
  const share = (band: number, gain: number, curve: number) =>
    Math.min(level * gain * band ** curve, full);
  const bass = share(low, GAIN.low, CURVE.low);
  const middle = share(mid, GAIN.mid, CURVE.mid);
  const treble = share(high, GAIN.high, CURVE.high);
  const nestedMid = low >= NESTS_FROM ? Math.min(middle, bass * NESTED) : middle;
  const outside = mid >= NESTS_FROM ? nestedMid : low >= NESTS_FROM ? bass : Infinity;
  out[0] = bass;
  out[1] = nestedMid;
  out[2] = Math.min(treble, outside * NESTED);
  return out;
}

/**
 * The silhouettes of a waveform's layers over `columns` pixel columns (and `pad` more on each
 * side, so that tiles drawn apart meet seamlessly): the shares of the slices added to their
 * column, then each layer's envelope smoothed (over `radii`) into one continuous outline, drawn
 * as filled shapes mirrored about the centre line, the first layer behind and the last in
 * front: opaque and nested, never blended.
 */
export class Envelopes {
  protected readonly layers: Float32Array[];
  private readonly peaks: Float32Array[];
  private readonly sums: Float32Array[];
  private readonly counts: Uint16Array;
  private readonly scratch: Float32Array;

  constructor(
    readonly columns: number,
    readonly pad: number,
    private readonly radii: readonly number[],
  ) {
    const size = columns + 2 * pad;
    const layer = () => new Float32Array(size);
    this.layers = radii.map(layer);
    this.peaks = radii.map(layer);
    this.sums = radii.map(layer);
    this.counts = new Uint16Array(size);
    this.scratch = new Float32Array(radii.length);
  }

  /** A slice with `shares` of the full height for each layer falls under `column`, from `-pad`
   * to `columns + pad - 1`. */
  put(column: number, shares: ArrayLike<number>) {
    const at = column + this.pad;
    if (at < 0 || at >= this.counts.length) return;
    for (let b = 0; b < this.layers.length; b++) {
      if (shares[b] > this.peaks[b][at]) this.peaks[b][at] = shares[b];
      this.sums[b][at] += shares[b];
    }
    this.counts[at]++;
  }

  /** Each column's value is made of its slices, then every layer smoothed over `ratio` device
   * pixels per CSS pixel and the pixels each slice spans (`pxPerSlice`: a view zoomed in draws
   * a slice over several, which would show as steps); `peaky` is how far a column is its
   * slices' highest rather than their mean. */
  settle(ratio: number, pxPerSlice: number, peaky = PEAK) {
    const scratch = new Float32Array(this.counts.length);
    const peak = peaky / (1 + Math.max(1 / pxPerSlice - 1, 0) / PEAK_FALLS_PER_SLICES);
    this.layers.forEach((layer, b) => {
      for (let i = 0; i < layer.length; i++) {
        const n = this.counts[i];
        layer[i] = n === 0 ? 0 : peak * this.peaks[b][i] + ((1 - peak) * this.sums[b][i]) / n;
      }
      const radius = Math.round(this.radii[b] * ratio + Math.max(pxPerSlice - 1, 0) / 2);
      smooth(layer, scratch, radius);
    });
    // a track's silence is a line, not a gap in the outline
    const outer = this.layers[0];
    for (let i = 0; i < outer.length; i++) {
      if (this.counts[i] > 0 && outer[i] < 0.004) outer[i] = 0.004;
    }
  }

  /** How much each layer adds to a stack at column `i` (from `-pad`), the first at the bottom:
   * what it holds of its own. */
  protected thickness(i: number, out: Float32Array) {
    for (let k = 0; k < this.layers.length; k++) out[k] = this.layers[k][i];
  }

  /** The height of the whole stack at column `i`. */
  private stackHeight(i: number): number {
    this.thickness(i, this.scratch);
    return this.scratch.reduce((total, part) => total + part, 0);
  }

  /** The height `share` of the columns' stacks stay under: what a whole track is scaled by, so
   * that a few peaks do not flatten the rest. */
  stackedLevel(share = 0.995): number {
    const heights = new Float32Array(this.columns);
    for (let i = 0; i < this.columns; i++) heights[i] = this.stackHeight(i + this.pad);
    heights.sort();
    return heights[Math.min(Math.floor(share * this.columns), this.columns - 1)] ?? 0;
  }

  /** The layers stacked on the line `baseline`, the first at the bottom, `height` high for a
   * share of 1, `scale` times their shares: a column whose stack would pass the height is
   * brought to it, the layers in proportion. Every column with slices keeps a line, the first
   * layer's. Of each layer, only its share `kept` is drawn, those over it lower by the rest. The
   * first column of the envelopes at `x0 - pad`. */
  protected drawStacked(
    ctx: Pick<
      OffscreenCanvasRenderingContext2D,
      'fillStyle' | 'beginPath' | 'moveTo' | 'lineTo' | 'closePath' | 'fill'
    >,
    colours: readonly string[],
    x0: number,
    baseline: number,
    height: number,
    scale: number,
    kept?: readonly number[],
  ) {
    const count = this.layers.length;
    const size = this.counts.length;
    const tops = this.layers.map(() => new Float32Array(size));
    const parts = this.scratch;
    for (let i = 0; i < size; i++) {
      this.thickness(i, parts);
      const total = parts.reduce((sum, part) => sum + part, 0);
      const fit = total * scale > 1 ? 1 / total : scale;
      const line = this.counts[i] > 0 ? 1 / height : 0;
      let top = 0;
      for (let k = 0; k < count; k++) {
        top += parts[k] * fit * (kept?.[k] ?? 1);
        tops[k][i] = Math.max(top, line);
      }
    }
    for (let k = count - 1; k >= 0; k--) {
      if (kept?.[k] === 0) continue;
      ctx.fillStyle = colours[k];
      stackShape(ctx, tops[k], x0 - this.pad, baseline, height);
    }
  }

  /** The silhouettes of `layers`, the first behind, `reach` high above and below `mid` for a
   * share of 1, `scale` times their shares (no more than the reach); the first column of the
   * envelopes at `x0 - pad`. */
  protected drawLayers(
    ctx: Pick<
      OffscreenCanvasRenderingContext2D,
      'fillStyle' | 'beginPath' | 'moveTo' | 'lineTo' | 'closePath' | 'fill'
    >,
    colours: readonly string[],
    x0: number,
    mid: number,
    reach: number,
    scale: number,
    layers: readonly Float32Array[] = this.layers,
  ) {
    layers.forEach((layer, b) => {
      ctx.fillStyle = colours[b];
      silhouette(ctx, layer, x0 - this.pad, mid, reach, scale);
    });
  }
}

/** The silhouettes of a waveform's three bands: the bass behind, the mids over it, the highs in
 * front. */
export class BandEnvelopes extends Envelopes {
  private readonly shares = new Float32Array(3);

  constructor(columns: number, pad: number) {
    super(columns, pad, [SMOOTHING.low, SMOOTHING.mid, SMOOTHING.high]);
  }

  get low(): Float32Array {
    return this.layers[0];
  }

  protected override thickness(i: number, out: Float32Array) {
    out[0] = this.layers[0][i] * STACKED.low;
    out[1] = this.layers[1][i] * STACKED.mid;
    out[2] = this.layers[2][i] * STACKED.high;
  }

  get mid(): Float32Array {
    return this.layers[1];
  }

  get high(): Float32Array {
    return this.layers[2];
  }

  /** The slice (`height`, `red`, `green`, `blue`) falls under `column`. */
  add(column: number, height: number, red: number, green: number, blue: number) {
    this.put(column, bandShares(height, red, green, blue, this.shares));
  }

  /** The slice `i` of `w` falls under `column`. */
  addSlice(column: number, w: Waveform, i: number) {
    this.add(column, w.height[i], w.red[i], w.green[i], w.blue[i]);
  }

  draw(
    ctx: Parameters<Envelopes['drawLayers']>[0],
    colours: Pick<Palette, 'low' | 'mid' | 'high'>,
    x0: number,
    mid: number,
    reach: number,
    scale = 1,
  ) {
    this.drawLayers(ctx, [colours.low, colours.mid, colours.high], x0, mid, reach, scale);
  }

  /** The bands as a stack on the line `baseline`, as a whole track is shown: the bass at the
   * bottom, the mids over it, the highs at the top. */
  drawStack(
    ctx: Parameters<Envelopes['drawStacked']>[0],
    colours: Pick<Palette, 'low' | 'mid' | 'high'>,
    x0: number,
    baseline: number,
    height: number,
    scale = 1,
  ) {
    this.drawStacked(ctx, [colours.low, colours.mid, colours.high], x0, baseline, height, scale);
  }
}

/** `values` smoothed in place to `radius` pixels: the highest of the pixels around, the mean of
 * those twice over (a triangle), so that a peak widens as little as the outline allows. */
export function smooth(values: Float32Array, scratch: Float32Array, radius: number) {
  if (radius <= 0) return;
  const n = values.length;
  const grown = Math.floor(radius / 2);
  const wide = radius - grown;
  for (let i = 0; i < n; i++) {
    let top = 0;
    for (let j = Math.max(i - grown, 0); j <= Math.min(i + grown, n - 1); j++) {
      if (values[j] > top) top = values[j];
    }
    scratch[i] = top;
  }
  for (let pass = 0; pass < 2; pass++) {
    const from = pass === 0 ? scratch : values;
    const to = pass === 0 ? values : scratch;
    for (let i = 0; i < n; i++) {
      let sum = 0;
      for (let j = i - wide; j <= i + wide; j++) sum += from[Math.min(Math.max(j, 0), n - 1)];
      to[i] = sum / (2 * wide + 1);
    }
  }
  values.set(scratch);
}

/** One filled shape, `values[i] * height` above `baseline` at the column `x + i`. */
function stackShape(
  ctx: Pick<
    OffscreenCanvasRenderingContext2D,
    'beginPath' | 'moveTo' | 'lineTo' | 'closePath' | 'fill'
  >,
  values: Float32Array,
  x: number,
  baseline: number,
  height: number,
) {
  ctx.beginPath();
  ctx.moveTo(x + 0.5, baseline);
  for (let i = 0; i < values.length; i++) ctx.lineTo(x + i + 0.5, baseline - values[i] * height);
  ctx.lineTo(x + values.length - 0.5, baseline);
  ctx.closePath();
  ctx.fill();
}

/** One filled shape, `values[i] * reach` above and below `mid` at the column `x + i`. */
function silhouette(
  ctx: Pick<
    OffscreenCanvasRenderingContext2D,
    'beginPath' | 'moveTo' | 'lineTo' | 'closePath' | 'fill'
  >,
  values: Float32Array,
  x: number,
  mid: number,
  reach: number,
  scale: number,
) {
  const n = values.length;
  const half = (i: number) => Math.min(values[i] * scale, 1) * reach;
  ctx.beginPath();
  ctx.moveTo(x + 0.5, mid);
  for (let i = 0; i < n; i++) ctx.lineTo(x + i + 0.5, mid - half(i));
  ctx.lineTo(x + n - 0.5, mid);
  for (let i = n - 1; i >= 0; i--) ctx.lineTo(x + i + 0.5, mid + half(i));
  ctx.closePath();
  ctx.fill();
}

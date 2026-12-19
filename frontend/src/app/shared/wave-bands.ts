import type { Waveform } from '../core/models/engine';
import type { Palette } from './palette';

/** The green of a slice whose mid band is the strongest (see the backend's envelope): its full
 * scale is this, not 255. */
const MID_FULL = 230;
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
const PEAK = 0.6;
const PEAK_FALLS_PER_SLICES = 4;
/** The radius (px at the ratio of 1) the envelope of each band is smoothed over, before and
 * after: the bass a swell, the highs keep their transients. */
const SMOOTHING = { low: 0.7, mid: 0.4, high: 0 };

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

  /** The level `share` of the columns stay under, of the strongest of the layers in each: what a
   * long view is scaled by, so that a few peaks do not flatten the rest. */
  level(share = 0.995): number {
    const outer = new Float32Array(this.columns);
    for (let i = 0; i < this.columns; i++) {
      const at = i + this.pad;
      let top = 0;
      for (const layer of this.layers) top = Math.max(top, layer[at]);
      outer[i] = top;
    }
    outer.sort();
    return outer[Math.min(Math.floor(share * this.columns), this.columns - 1)] ?? 0;
  }

  /** The silhouettes, the first layer behind, `reach` high above and below `mid` for a share
   * of 1, `scale` times their shares (no more than the reach); the first column of the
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
  ) {
    this.layers.forEach((layer, b) => {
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
}

/** `values` smoothed in place to `radius` pixels: the highest of the pixels around, the mean of
 * those twice over (a triangle), so that a peak widens as little as the outline allows. */
function smooth(values: Float32Array, scratch: Float32Array, radius: number) {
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

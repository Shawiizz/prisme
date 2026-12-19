import type { Waveform } from '../core/models/engine';
import { PEAK, PEAK_FALLS_PER_SLICES, smooth } from './wave-bands';
import type { Palette } from './palette';

/** How much the bands weaker than the strongest of a column count for in its colour: the more,
 * the more the colours stand apart, where bands of alike strength would only whiten them. */
const SHARPNESS = 2;

/** The radius (px at the ratio of 1) the outline is smoothed over. */
const SMOOTHING = 0.5;

type Spectrum = Pick<Palette, 'spectrum'>;

/** `#rgb` or `#rrggbb` as its three channels. */
export function channels(colour: string): [number, number, number] {
  const hex = colour.trim().replace(/^#/, '');
  const full = hex.length === 3 ? [...hex].map((c) => c + c).join('') : hex;
  const n = /^[0-9a-f]{6}$/i.test(full) ? parseInt(full, 16) : 0xffffff;
  return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
}

/**
 * The outline of a waveform in the colour of what plays, as Prisme drew it first: each column
 * as high as its loudest slices and in the mix of the three colours of the spectrum its slices
 * hold, each as bright as the band is strong in them: light through a prism. Made over `columns` pixel columns (and `pad` more on each side, so that tiles drawn
 * apart meet seamlessly).
 */
export class SpectrumEnvelopes {
  private readonly size: number;
  private readonly peaks: Float32Array;
  private readonly sums: Float32Array;
  private readonly counts: Uint16Array;
  /** The bands of each column, weighed by the height of the slices (three per column). */
  private readonly mixes: Float32Array;
  private readonly heights: Float32Array;

  constructor(
    readonly columns: number,
    readonly pad: number,
  ) {
    this.size = columns + 2 * pad;
    this.peaks = new Float32Array(this.size);
    this.sums = new Float32Array(this.size);
    this.counts = new Uint16Array(this.size);
    this.mixes = new Float32Array(3 * this.size);
    this.heights = new Float32Array(this.size);
  }

  /** The slice `i` of `w` falls under `column`, from `-pad` to `columns + pad - 1`. */
  addSlice(column: number, w: Waveform, i: number) {
    this.add(column, w.height[i], w.red[i], w.green[i], w.blue[i]);
  }

  /** The slice (`height`, `red`, `green`, `blue`) falls under `column`. */
  add(column: number, height: number, red: number, green: number, blue: number) {
    const at = column + this.pad;
    if (at < 0 || at >= this.size) return;
    const tall = height / 255;
    if (tall > this.peaks[at]) this.peaks[at] = tall;
    this.sums[at] += tall;
    this.counts[at]++;
    this.mixes[3 * at] += tall * (red / 255);
    this.mixes[3 * at + 1] += tall * (green / 255);
    this.mixes[3 * at + 2] += tall * (blue / 255);
  }

  /** Each column's height made of its slices' highest and their mean (`peaky` the share of the
   * highest), the outline smoothed over `ratio` device pixels per CSS pixel and the pixels each
   * slice spans (`pxPerSlice`). */
  settle(ratio: number, pxPerSlice: number, peaky = PEAK) {
    const peak = peaky / (1 + Math.max(1 / pxPerSlice - 1, 0) / PEAK_FALLS_PER_SLICES);
    for (let i = 0; i < this.size; i++) {
      const n = this.counts[i];
      this.heights[i] = n === 0 ? 0 : peak * this.peaks[i] + ((1 - peak) * this.sums[i]) / n;
    }
    const radius = Math.round(SMOOTHING * ratio + Math.max(pxPerSlice - 1, 0) / 2);
    smooth(this.heights, new Float32Array(this.size), radius);
  }

  /** The height `share` of the columns stay under: what a whole track is scaled by, so that a
   * few peaks do not flatten the rest. */
  stackedLevel(share = 0.995): number {
    const heights = this.heights.slice(this.pad, this.pad + this.columns).sort();
    return heights[Math.min(Math.floor(share * this.columns), this.columns - 1)] ?? 0;
  }

  /** The silhouette mirrored about `mid`, `reach` high for a height of 1; the first column of
   * the envelopes at `x0 - pad`. */
  draw(
    ctx: Pick<OffscreenCanvasRenderingContext2D, 'fillStyle' | 'fillRect'>,
    colours: Spectrum,
    x0: number,
    mid: number,
    reach: number,
    scale = 1,
  ) {
    this.columnsDrawn(
      ctx,
      colours,
      (i, x) => {
        const half = Math.max(Math.min(this.heights[i] * scale, 1) * reach, 0.5);
        ctx.fillRect(x, mid - half, 1, 2 * half);
      },
      x0,
    );
  }

  /** The silhouette standing on the line `baseline`, `height` high for a height of 1 times
   * `scale`. */
  drawStack(
    ctx: Pick<OffscreenCanvasRenderingContext2D, 'fillStyle' | 'fillRect'>,
    colours: Spectrum,
    x0: number,
    baseline: number,
    height: number,
    scale = 1,
  ) {
    this.columnsDrawn(
      ctx,
      colours,
      (i, x) => {
        const top = Math.max(Math.min(this.heights[i] * scale, 1) * height, 1);
        ctx.fillRect(x, baseline - top, 1, top);
      },
      x0,
    );
  }

  private columnsDrawn(
    ctx: Pick<OffscreenCanvasRenderingContext2D, 'fillStyle'>,
    colours: Spectrum,
    draw: (column: number, x: number) => void,
    x0: number,
  ) {
    const [low, mid, high] = [
      colours.spectrum.low,
      colours.spectrum.mid,
      colours.spectrum.high,
    ].map(channels);
    const written = new Map<number, string>();
    for (let i = 0; i < this.size; i++) {
      if (this.counts[i] === 0) continue;
      const weight = this.sums[i] === 0 ? 1 : this.sums[i];
      const bands = [0, 1, 2].map((k) => this.mixes[3 * i + k] / weight);
      const key = this.key(bands);
      let colour = written.get(key);
      if (colour === undefined) {
        colour = this.mixed(bands, [low, mid, high]);
        written.set(key, colour);
      }
      ctx.fillStyle = colour;
      draw(i, x0 - this.pad + i);
    }
  }

  /** The bands in steps of 1/64: few colours to write. */
  private key(bands: number[]): number {
    return bands.reduce((key, band) => key * 65 + Math.round(64 * Math.min(band, 1)), 1);
  }

  /** The colours of the spectrum added as much as each band stands up to the strongest, brought
   * down to what a screen shows where they would pass it. */
  private mixed(bands: number[], colours: [number, number, number][]): string {
    const out = [0, 0, 0];
    const strongest = Math.max(...bands, Number.EPSILON);
    bands.forEach((band, k) => {
      const share = (band / strongest) ** SHARPNESS;
      for (let c = 0; c < 3; c++) out[c] += share * colours[k][c];
    });
    const fit = Math.max(...out) > 255 ? 255 / Math.max(...out) : 1;
    return `rgb(${out.map((c) => Math.round(c * fit)).join(',')})`;
  }
}

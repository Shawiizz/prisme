import { BandEnvelopes } from './wave-bands';
import { SpectrumEnvelopes } from './wave-spectrum';
import { StemEnvelopes, type StemWave } from './wave-stems';
import type { Palette } from './palette';
import type { Waveform } from '../core/models/engine';
import type { WaveStyle } from '../core/models/backend';

/** The width (CSS px) over which the bands give way to the parts where a separation ends. */
const RAMP_PX = 14;

type Canvas = OffscreenCanvas;
type Context = CanvasRenderingContext2D | OffscreenCanvasRenderingContext2D;
type Colours = Pick<Palette, 'low' | 'mid' | 'high' | 'spectrum' | 'stems' | 'line2'>;

/** What draws the bands of a track: three nested silhouettes, or one outline in the colour of
 * what plays. */
type Bands = BandEnvelopes | SpectrumEnvelopes;

/** How much of each of `columns` columns shows the parts, 0 to 255, from the `coverage` of the
 * columns (from `-pad`, the share of their slices that are separated): the parts where they
 * are separated, eased in and out over `RAMP_PX` at the `ratio` of device pixels. */
export function columnMask(
  coverage: Float32Array,
  pad: number,
  columns: number,
  ratio: number,
): Uint8Array {
  const radius = Math.max(Math.round((RAMP_PX * ratio) / 2), 1);
  const at = (i: number) => coverage[Math.min(Math.max(i, 0), coverage.length - 1)];
  const mask = new Uint8Array(columns);
  for (let x = 0; x < columns; x++) {
    let sum = 0;
    for (let k = -radius; k <= radius; k++) sum += at(x + pad + k);
    const share = sum / (2 * radius + 1);
    // a smooth step: the ramp reads as a wipe, not as a ruler
    mask[x] = Math.round(255 * share * share * (3 - 2 * share));
  }
  return mask;
}

/**
 * The silhouettes of a waveform over `columns` pixel columns: its bands, its separated track's
 * parts, or, while a track is being separated, the parts where it is and the bands elsewhere,
 * the one giving way to the other over a few pixels.
 */
export class Silhouettes {
  private readonly bands: Bands | null;
  private readonly parts: StemEnvelopes | null;
  private ratio = 1;

  constructor(
    private readonly columns: number,
    private readonly pad: number,
    stems: StemWave | null,
    style: WaveStyle = 'rekordbox',
  ) {
    this.parts = stems ? new StemEnvelopes(columns, pad, stems) : null;
    this.bands =
      stems && !stems.covered
        ? null
        : style === 'prisme'
          ? new SpectrumEnvelopes(columns, pad)
          : new BandEnvelopes(columns, pad);
  }

  /** The slice `i` of `w` falls under `column`, from `-pad` to `columns + pad - 1`. */
  addSlice(column: number, w: Waveform, i: number) {
    this.bands?.addSlice(column, w, i);
    this.parts?.addSlice(column, w, i);
  }

  /** The slice (`height`, `red`, `green`, `blue`) of a track's overview falls under `column`:
   * its bands only, an overview knowing nothing of the parts. */
  add(column: number, height: number, red: number, green: number, blue: number) {
    this.bands?.add(column, height, red, green, blue);
  }

  /** The columns made of their slices and smoothed (see `Envelopes.settle`). */
  settle(ratio: number, pxPerSlice: number, peaky?: number) {
    this.ratio = ratio;
    this.bands?.settle(ratio, pxPerSlice, peaky);
    this.parts?.settle(ratio, pxPerSlice);
  }

  /** The height `share` of the columns' stacks stay under, for the whole track's strip. */
  stackedLevel(): number {
    return Math.max(this.bands?.stackedLevel() ?? 0, this.parts?.stackedLevel() ?? 0);
  }

  /** The silhouettes mirrored about `mid`, `reach` high at most, of each part of a separated
   * track its share `heard`. */
  draw(ctx: Context, colours: Colours, mid: number, reach: number, heard: readonly number[] = []) {
    this.render(
      ctx,
      (target) => this.bands?.draw(target, colours, 0, mid, reach),
      (target) => this.parts?.draw(target, colours, 0, mid, reach, heard),
    );
  }

  /** The silhouettes stacked on the line `baseline`, `height` high for the highest, `scale`
   * times their shares, of each part of a separated track its share `heard`. */
  drawStack(
    ctx: Context,
    colours: Colours,
    baseline: number,
    height: number,
    scale: number,
    heard: readonly number[] = [],
  ) {
    this.render(
      ctx,
      (target) => this.bands?.drawStack(target, colours, 0, baseline, height, scale),
      (target) => this.parts?.drawStack(target, colours, 0, baseline, height, heard, scale),
    );
  }

  private render(ctx: Context, bands: (ctx: Context) => void, parts: (ctx: Context) => void) {
    if (!this.bands || !this.parts) {
      bands(ctx);
      parts(ctx);
      return;
    }
    const { width, height } = ctx.canvas;
    const mask = columnMask(this.parts!.coverage(), this.pad, this.columns, this.ratio);
    const layer = (draw: (ctx: Context) => void, alpha: Uint8Array) => {
      const image: Canvas = new OffscreenCanvas(width, height);
      const target = image.getContext('2d')!;
      draw(target);
      target.globalCompositeOperation = 'destination-in';
      target.drawImage(this.columnsOf(alpha), 0, 0, width, 1, 0, 0, width, height);
      return image;
    };
    ctx.drawImage(
      layer(
        bands,
        mask.map((a) => 255 - a),
      ),
      0,
      0,
    );
    ctx.drawImage(layer(parts, mask), 0, 0);
  }

  /** `alpha` as a one pixel high canvas, to be stretched over a layer's height. */
  private columnsOf(alpha: Uint8Array): Canvas {
    const row = new OffscreenCanvas(alpha.length, 1);
    const image = new ImageData(alpha.length, 1);
    alpha.forEach((a, i) => {
      image.data[4 * i + 3] = a;
    });
    row.getContext('2d')!.putImageData(image, 0, 0);
    return row;
  }
}

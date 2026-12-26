import { columnMask, Silhouettes } from './wave-blend';
import type { Palette } from './palette';
import type { StemWave } from './wave-stems';
import type { Waveform } from '../core/models/engine';

const COLOURS = {
  low: 'low',
  mid: 'mid',
  high: 'high',
  stems: { vocals: 'v', drums: 'd', bass: 'b', melody: 'm', instrumental: 'i' },
  line2: 'grey',
  spectrum: { low: '#f00', mid: '#0f0', high: '#00f' },
} as Pick<Palette, 'low' | 'mid' | 'high' | 'spectrum' | 'stems' | 'line2'>;

function waveOf(slices: number): Waveform {
  const flat = new Uint8Array(slices).fill(200);
  return {
    slicesPerSecond: 150,
    slices,
    height: flat,
    red: flat,
    green: flat,
    blue: flat,
    changedFrom: 0,
  };
}

/** A context recording the colours it fills and the images it draws. */
function recorder(width = 16, height = 20) {
  const fills: string[] = [];
  const images: unknown[] = [];
  let colour = '';
  const ctx = {
    canvas: { width, height },
    set fillStyle(value: string) {
      colour = value;
    },
    globalCompositeOperation: 'source-over',
    beginPath: () => undefined,
    moveTo: () => undefined,
    lineTo: () => undefined,
    closePath: () => undefined,
    fill: () => fills.push(colour),
    drawImage: (image: unknown) => images.push(image),
    putImageData: () => undefined,
  };
  return { ctx: ctx as unknown as OffscreenCanvasRenderingContext2D, fills, images };
}

function silhouettes(stems: StemWave | null) {
  const columns = 16;
  const envelopes = new Silhouettes(columns, 0, stems);
  const w = waveOf(columns);
  for (let x = 0; x < columns; x++) envelopes.addSlice(x, w, x);
  envelopes.settle(1, 1);
  return envelopes;
}

const rows = [40, 80, 100, 60].map((level) => new Uint8Array(16).fill(level));
const wave = (covered: Uint8Array | null): StemWave => ({
  rows,
  covered,
  revision: 1,
});

const HEARD = [1, 1, 1, 1];

describe('columnMask', () => {
  const ramp = (first: number, last: number) => {
    const coverage = new Float32Array(100);
    coverage.fill(1, first, last);
    return columnMask(coverage, 0, 100, 1);
  };

  it('shows the parts all along where everything is separated, and none where nothing is', () => {
    expect([...ramp(0, 100)].every((a) => a === 255)).toBe(true);
    expect([...ramp(0, 0)].every((a) => a === 0)).toBe(true);
  });

  it('eases from the bands to the parts over a few columns, never back', () => {
    const mask = [...ramp(0, 50)];
    expect(mask[10]).toBe(255);
    expect(mask[90]).toBe(0);
    const between = mask.filter((a) => a > 0 && a < 255).length;
    expect(between).toBeGreaterThan(4);
    expect(between).toBeLessThan(20);
    expect(mask.every((a, i) => i === 0 || a <= mask[i - 1])).toBe(true);
  });

  it('eases over as many device pixels as the screen has more of them', () => {
    const wide = (ratio: number) => {
      const coverage = new Float32Array(100).fill(1, 0, 50);
      return [...columnMask(coverage, 0, 100, ratio)].filter((a) => a > 0 && a < 255).length;
    };
    expect(wide(2)).toBeGreaterThan(wide(1));
  });
});

describe('Silhouettes', () => {
  let layers: number;
  beforeEach(() => {
    layers = 0;
    vi.stubGlobal(
      'OffscreenCanvas',
      class {
        constructor(
          readonly width: number,
          readonly height: number,
        ) {
          layers++;
        }
        getContext() {
          return recorder(this.width, this.height).ctx;
        }
      },
    );
    vi.stubGlobal(
      'ImageData',
      class {
        data: Uint8ClampedArray;
        constructor(w: number) {
          this.data = new Uint8ClampedArray(4 * w);
        }
      },
    );
  });
  afterEach(() => vi.unstubAllGlobals());

  it('draws the bands of a track not separated', () => {
    const { ctx, fills } = recorder();
    silhouettes(null).draw(ctx, COLOURS, 10, 10, HEARD);
    expect(fills).toEqual(['low', 'mid', 'high']);
    expect(layers).toBe(0);
  });

  it('draws the parts alone of a track separated all along', () => {
    const { ctx, fills } = recorder();
    silhouettes(wave(null)).draw(ctx, COLOURS, 10, 10, HEARD);
    expect(fills).toEqual(['m', 'b', 'd', 'v']);
    expect(layers).toBe(0);
  });

  it('draws the bands and the parts each on a layer where a track is separated in part', () => {
    const { ctx, fills, images } = recorder();
    silhouettes(wave(Uint8Array.from({ length: 16 }, (_, i) => (i < 8 ? 1 : 0)))).draw(
      ctx,
      COLOURS,
      10,
      10,
    );
    expect(fills).toEqual([]);
    expect(images).toHaveLength(2);
    // a layer each, and the one row of the columns to cut each by
    expect(layers).toBe(4);
  });

  it('draws the stack of the parts on their line, the bands as the track alone does', () => {
    const { ctx, fills } = recorder();
    const all = silhouettes(wave(null));
    all.drawStack(ctx, COLOURS, 20, 19, 1 / all.stackedLevel(), HEARD);
    expect(fills).toEqual(['v', 'm', 'd', 'b']);
  });
});

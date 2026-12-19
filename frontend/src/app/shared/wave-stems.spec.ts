import { sameStemWave, StemEnvelopes, stemShares, type StemWave } from './wave-stems';
import type { Palette } from './palette';
import type { Waveform } from '../core/models/engine';

const COLOURS = {
  stems: { vocals: 'green', drums: 'blue', bass: 'orange', melody: 'pink', instrumental: 'pink' },
  line2: 'grey',
} as Pick<Palette, 'stems' | 'line2'>;

function waveOf(slices: number, height: number): Waveform {
  const flat = new Uint8Array(slices).fill(height);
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

/** The colours `draw` fills, in order. */
function filled(envelopes: StemEnvelopes) {
  const colours: string[] = [];
  let colour = '';
  envelopes.draw(
    {
      set fillStyle(value: string | CanvasGradient | CanvasPattern) {
        colour = String(value);
      },
      beginPath: () => undefined,
      moveTo: () => undefined,
      lineTo: () => undefined,
      closePath: () => undefined,
      fill: () => colours.push(colour),
    } as unknown as CanvasRenderingContext2D,
    COLOURS,
    0,
    50,
    50,
  );
  return colours;
}

function drawn(wave: StemWave, rows = wave.rows) {
  const envelopes = new StemEnvelopes(8, 0, { ...wave, rows });
  const w = waveOf(rows[0].length, 200);
  for (let x = 0; x < 8; x++) envelopes.addSlice(x, w, x);
  envelopes.settle(1, 1);
  return envelopes;
}

describe('stemShares', () => {
  it('outlines the slice with all its parts and nests one part less in each layer inside', () => {
    const [outer, ...inner] = Array.from(stemShares(200, [60, 30, 90, 40], new Float32Array(4)));
    expect(outer).toBeCloseTo(200 / 255, 5);
    expect([outer, ...inner].every((share, i, all) => i === 0 || share < all[i - 1])).toBe(true);
    const weights = [60, 30, 90, 40].map((level) => (level / 255) ** 0.6);
    const total = weights.reduce((sum, weight) => sum + weight, 0);
    expect(inner.at(-1)).toBeCloseTo((200 / 255) * (weights[0] / total), 5);
  });

  it('keeps a loud part from drowning those that play softly', () => {
    // the vocals, the drums, the bass, the melody: the drums fifty times the vocals' power
    const [outer, ...inner] = Array.from(stemShares(255, [10, 200, 30, 30], new Float32Array(4)));
    const ring = (layer: number) =>
      layer === inner.length ? inner[layer - 1] : [outer, ...inner][layer] - inner[layer];
    const rings = [0, 1, 2].map(ring);
    expect(Math.max(...rings, inner[inner.length - 1])).toBeLessThan(0.6);
    expect(inner[inner.length - 1]).toBeGreaterThan(0.08);
  });

  it('gives a part nothing of its own a layer as wide as the one outside it', () => {
    const shares = stemShares(255, [0, 100], new Float32Array(2));
    expect(shares[1]).toBe(0);
    expect(shares[0]).toBe(1);
  });

  it('draws nothing of a silent slice', () => {
    expect(Array.from(stemShares(200, [0, 0, 0, 0], new Float32Array(4)))).toEqual([0, 0, 0, 0]);
  });
});

describe('StemEnvelopes', () => {
  const rows = [
    new Uint8Array(8).fill(40),
    new Uint8Array(8).fill(80),
    new Uint8Array(8).fill(100),
    new Uint8Array(8).fill(60),
  ];

  it('draws the melody behind to the vocals at the core, each in its colour', () => {
    const wave = { rows, covered: null, revision: 1, muted: [false, false, false, false] };
    expect(filled(drawn(wave))).toEqual(['pink', 'orange', 'blue', 'green']);
  });

  it('draws a muted part grey, in its place', () => {
    const wave = { rows, covered: null, revision: 1, muted: [false, true, false, true] };
    expect(filled(drawn(wave))).toEqual(['grey', 'orange', 'grey', 'green']);
  });

  it('draws the vocals and the instrumental of a track separated in two', () => {
    const wave = { rows: rows.slice(0, 2), covered: null, revision: 1, muted: [false, false] };
    expect(filled(drawn(wave))).toEqual(['pink', 'green']);
  });

  it('knows which columns are separated, a part not read adding nothing to them', () => {
    const covered = Uint8Array.from([1, 1, 1, 1, 0, 0, 0, 0]);
    const envelopes = drawn({ rows, covered, revision: 1, muted: [false, false, false, false] });
    expect([...envelopes.coverage()]).toEqual([1, 1, 1, 1, 0, 0, 0, 0]);
    expect(envelopes.stackedLevel()).toBeGreaterThan(0);
  });

  it('keeps the track outline whatever is muted', () => {
    const open = { rows, covered: null, revision: 1, muted: [false, false, false, false] };
    const shut = { rows, covered: null, revision: 1, muted: [true, true, true, true] };
    expect(drawn(open).stackedLevel()).toBeCloseTo(drawn(shut).stackedLevel(), 6);
  });
});

describe('StemEnvelopes stacked', () => {
  const rows = [
    new Uint8Array(8).fill(40),
    new Uint8Array(8).fill(80),
    new Uint8Array(8).fill(100),
    new Uint8Array(8).fill(60),
  ];

  /** The colours `drawStack` fills, in order, and the height of the first. */
  function stack(envelopes: StemEnvelopes) {
    const shapes: { colour: string; top: number }[] = [];
    let colour = '';
    let top = 0;
    envelopes.drawStack(
      {
        set fillStyle(value: string | CanvasGradient | CanvasPattern) {
          colour = String(value);
        },
        beginPath: () => undefined,
        moveTo: () => undefined,
        lineTo: (_x: number, y: number) => (top = Math.max(top, 100 - y)),
        closePath: () => undefined,
        fill: () => {
          shapes.push({ colour, top });
          top = 0;
        },
      } as unknown as CanvasRenderingContext2D,
      COLOURS,
      0,
      100,
      100,
    );
    return shapes;
  }

  it('stacks the vocals over the melody over the drums over the bass', () => {
    const wave = { rows, covered: null, revision: 1, muted: [false, false, false, false] };
    const shapes = stack(drawn(wave));
    expect(shapes.map((s) => s.colour)).toEqual(['green', 'pink', 'blue', 'orange']);
    expect(shapes[0].top).toBeGreaterThan(shapes[1].top);
    expect(shapes[2].top).toBeGreaterThan(shapes[3].top);
  });

  it('draws a muted part grey, in its place in the stack', () => {
    const wave = { rows, covered: null, revision: 1, muted: [false, true, false, true] };
    expect(stack(drawn(wave)).map((s) => s.colour)).toEqual(['green', 'grey', 'grey', 'orange']);
  });

  it('stacks the vocals over the instrumental of a track separated in two', () => {
    const wave = { rows: rows.slice(0, 2), covered: null, revision: 1, muted: [false, false] };
    expect(stack(drawn(wave)).map((s) => s.colour)).toEqual(['green', 'pink']);
  });
});

describe('sameStemWave', () => {
  const rows = [new Uint8Array(1)];

  it('tells waves alike by their levels and the parts muted', () => {
    expect(
      sameStemWave(
        { rows, covered: null, revision: 1, muted: [false] },
        { rows, covered: null, revision: 1, muted: [false] },
      ),
    ).toBe(true);
    expect(
      sameStemWave(
        { rows, covered: null, revision: 1, muted: [false] },
        { rows, covered: null, revision: 1, muted: [true] },
      ),
    ).toBe(false);
    expect(
      sameStemWave(
        { rows, covered: null, revision: 1, muted: [false] },
        { rows, covered: null, revision: 2, muted: [false] },
      ),
    ).toBe(false);
    expect(
      sameStemWave(
        { rows, covered: null, revision: 1, muted: [false] },
        { rows: [...rows], covered: null, revision: 1, muted: [false] },
      ),
    ).toBe(false);
    expect(sameStemWave(null, null)).toBe(true);
    expect(sameStemWave(null, { rows, covered: null, revision: 1, muted: [false] })).toBe(false);
  });
});

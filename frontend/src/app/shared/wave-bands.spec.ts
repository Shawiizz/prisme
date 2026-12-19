import { BandEnvelopes, bandShares } from './wave-bands';

const COLOURS = { low: 'blue', mid: 'orange', high: 'white' };

/** What `BandEnvelopes.draw` fills, in order: its colour and the heights above the centre. */
function drawn(envelopes: BandEnvelopes, scale = 1, mid = 100, reach = 100) {
  const shapes: { colour: string; tops: number[] }[] = [];
  let colour = '';
  let tops: number[] = [];
  envelopes.draw(
    {
      set fillStyle(value: string | CanvasGradient | CanvasPattern) {
        colour = String(value);
      },
      beginPath: () => (tops = []),
      moveTo: () => undefined,
      lineTo: (_x: number, y: number) => tops.push(mid - y),
      closePath: () => undefined,
      fill: () => shapes.push({ colour, tops: tops.filter((top) => top >= 0) }),
    } as unknown as CanvasRenderingContext2D,
    COLOURS,
    0,
    mid,
    reach,
    scale,
  );
  return shapes;
}

/** What `BandEnvelopes.drawStack` fills, in order: its colour and the heights above the
 * baseline. */
function stacked(envelopes: BandEnvelopes, scale = 1, height = 100) {
  const shapes: { colour: string; tops: number[] }[] = [];
  let colour = '';
  let tops: number[] = [];
  envelopes.drawStack(
    {
      set fillStyle(value: string | CanvasGradient | CanvasPattern) {
        colour = String(value);
      },
      beginPath: () => (tops = []),
      moveTo: () => undefined,
      lineTo: (_x: number, y: number) => tops.push(height - y),
      closePath: () => undefined,
      fill: () => shapes.push({ colour, tops: tops.slice(0, -1) }),
    } as unknown as CanvasRenderingContext2D,
    COLOURS,
    0,
    height,
    height,
    scale,
  );
  return shapes;
}

/** `columns` columns of slices all alike. */
function steady(slice: [number, number, number, number], columns = 24) {
  const envelopes = new BandEnvelopes(columns, 0);
  for (let x = 0; x < columns; x++) envelopes.add(x, ...slice);
  envelopes.settle(1, 1);
  return envelopes;
}

describe('bandShares', () => {
  it('nests the bands of a slice with bass: the bass outside, the mids inside it, the highs at the core', () => {
    const [low, mid, high] = bandShares(200, 255, 120, 40);
    expect(low).toBeGreaterThan(mid);
    expect(mid).toBeGreaterThan(high);
  });

  it('keeps the bass the outermost when every band is as strong', () => {
    const [low, mid, high] = bandShares(200, 255, 230, 255);
    expect(low).toBeGreaterThan(mid);
    expect(low).toBeGreaterThan(high);
  });

  it('lets the strongest band be the highest when the bass is absent', () => {
    const [low, mid, high] = bandShares(200, 0, 0, 255);
    expect(low).toBe(0);
    expect(mid).toBe(0);
    expect(high).toBeGreaterThan(0);
  });

  it('draws nothing of a silent slice and never above its height', () => {
    expect(Array.from(bandShares(0, 255, 230, 255))).toEqual([0, 0, 0]);
    for (const share of bandShares(120, 255, 230, 255))
      expect(share).toBeLessThanOrEqual(120 / 255);
  });
});

describe('BandEnvelopes', () => {
  it('fills the bass first and the highs last, one shape each', () => {
    const colours = drawn(steady([200, 255, 120, 40])).map((s) => s.colour);
    expect(colours).toEqual(['blue', 'orange', 'white']);
  });

  it('draws the bass over the mids over the highs of a slice with all three', () => {
    const [low, mid, high] = drawn(steady([200, 255, 120, 90])).map((s) => Math.max(...s.tops));
    expect(low).toBeGreaterThan(mid);
    expect(mid).toBeGreaterThan(high);
  });

  it('smooths a lone peak into a continuous outline, wider and lower than a column', () => {
    const envelopes = new BandEnvelopes(40, 0);
    for (let x = 0; x < 40; x++) envelopes.add(x, x === 20 ? 255 : 0, 255, 230, 255);
    envelopes.settle(1, 1);
    const low = Array.from(envelopes.low);
    expect(low[20]).toBeLessThan(255 / 255);
    expect(low[18]).toBeGreaterThan(0);
    expect(low[22]).toBeGreaterThan(0);
    // rising to the peak, falling from it
    for (let x = 1; x <= 20; x++) expect(low[x]).toBeGreaterThanOrEqual(low[x - 1] - 1e-6);
    for (let x = 21; x < 40; x++) expect(low[x]).toBeLessThanOrEqual(low[x - 1] + 1e-6);
  });

  it('smooths the highs less than the bass', () => {
    const envelopes = new BandEnvelopes(40, 0);
    for (let x = 0; x < 40; x++) envelopes.add(x, x === 20 ? 255 : 0, 255, 230, 255);
    envelopes.settle(1, 1);
    const reach = (band: Float32Array) => band.filter((v) => v > 0.001).length;
    expect(reach(envelopes.high)).toBeLessThan(reach(envelopes.low));
  });

  it('keeps a line where the track is silent, and nothing where it is not', () => {
    const envelopes = new BandEnvelopes(10, 0);
    for (let x = 0; x < 5; x++) envelopes.add(x, 0, 0, 0, 0);
    envelopes.settle(1, 1);
    expect(envelopes.low[1]).toBeGreaterThan(0);
    expect(envelopes.low[9]).toBe(0);
  });

  it('meets across the tiles: the same outline from the columns beyond the edges', () => {
    const slices = Array.from({ length: 64 }, (_, i) => 60 + 190 * Math.abs(Math.sin(i / 5)));
    const fill = (from: number, columns: number, pad: number) => {
      const envelopes = new BandEnvelopes(columns, pad);
      for (let x = -pad; x < columns + pad; x++) {
        const i = from + x;
        if (i >= 0 && i < slices.length) envelopes.add(x, slices[i], 255, 130, 80);
      }
      envelopes.settle(1, 1);
      return envelopes;
    };
    const whole = fill(0, 64, 0);
    const left = fill(0, 32, 8);
    const right = fill(32, 32, 8);
    // away from the track's start and end, drawn alone
    for (let x = 8; x < 32; x++) expect(left.low[x + 8]).toBeCloseTo(whole.low[x], 5);
    for (let x = 0; x < 24; x++) expect(right.low[x + 8]).toBeCloseTo(whole.low[32 + x], 5);
  });
});

describe('BandEnvelopes stacked', () => {
  it('stacks the highs over the mids over the bass, from the line up', () => {
    const shapes = stacked(steady([200, 255, 140, 90]));
    expect(shapes.map((s) => s.colour)).toEqual(['white', 'orange', 'blue']);
    const [high, mid, low] = shapes.map((s) => s.tops[12]);
    expect(low).toBeGreaterThan(0);
    expect(mid).toBeGreaterThan(low);
    expect(high).toBeGreaterThan(mid);
  });

  it('scales the loud columns to the full height, no further, the bands in proportion', () => {
    const envelopes = steady([120, 255, 120, 40]);
    const level = envelopes.stackedLevel();
    expect(level).toBeGreaterThan(0);
    const exactly = stacked(envelopes, 1 / level).map((s) => Math.max(...s.tops));
    expect(exactly[0]).toBeCloseTo(100, 3);
    const more = stacked(envelopes, 3 / level);
    expect(Math.max(...more[0].tops)).toBeCloseTo(100, 3);
    const share = (scale: number) => {
      const [, mid, low] = stacked(envelopes, scale).map((s) => s.tops[12]);
      return mid / low;
    };
    expect(share(3 / level)).toBeCloseTo(share(10 / level), 3);
  });

  it('keeps a line of the bass where the track is quiet, and nothing past its end', () => {
    const envelopes = new BandEnvelopes(10, 0);
    for (let x = 0; x < 5; x++) envelopes.add(x, 0, 0, 0, 0);
    envelopes.settle(1, 1);
    const low = stacked(envelopes).at(-1)!;
    expect(low.tops[1]).toBeCloseTo(1, 5);
    expect(low.tops[9]).toBe(0);
  });
});

import { SpectrumEnvelopes, channels } from './wave-spectrum';

const SPECTRUM = { spectrum: { low: '#ff0000', mid: '#00ff00', high: '#0000ff' } };

/** What `draw` fills: the colour and the vertical extent of each column. */
function columns(envelopes: SpectrumEnvelopes) {
  const out: { colour: string; y: number; height: number }[] = [];
  let colour = '';
  envelopes.draw(
    {
      set fillStyle(value: string | CanvasGradient | CanvasPattern) {
        colour = String(value);
      },
      fillRect: (_x: number, y: number, _w: number, height: number) =>
        out.push({ colour, y, height }),
    } as unknown as CanvasRenderingContext2D,
    SPECTRUM,
    0,
    100,
    100,
  );
  return out;
}

function steady(slice: [number, number, number, number], count = 6) {
  const envelopes = new SpectrumEnvelopes(count, 0);
  for (let x = 0; x < count; x++) envelopes.add(x, ...slice);
  envelopes.settle(1, 1);
  return envelopes;
}

describe('channels', () => {
  it('reads #rrggbb and #rgb', () => {
    expect(channels('#ff8000')).toEqual([255, 128, 0]);
    expect(channels(' #0af ')).toEqual([0, 170, 255]);
  });

  it('gives white for what is not a hex colour', () => {
    expect(channels('red')).toEqual([255, 255, 255]);
    expect(channels('')).toEqual([255, 255, 255]);
  });
});

describe('SpectrumEnvelopes', () => {
  it('draws a column in the colour of the band that holds its slices', () => {
    expect(columns(steady([200, 255, 0, 0])).map((c) => c.colour)).toEqual(
      Array(6).fill('rgb(255,0,0)'),
    );
    expect(columns(steady([200, 0, 255, 0]))[0].colour).toBe('rgb(0,255,0)');
    expect(columns(steady([200, 0, 0, 255]))[0].colour).toBe('rgb(0,0,255)');
  });

  it('mixes the colours of the bands as far as they stand up to the strongest', () => {
    expect(columns(steady([200, 255, 255, 0]))[0].colour).toBe('rgb(255,255,0)');
    const [bass] = columns(steady([200, 255, 128, 0]));
    const [, green] = /rgb\(\d+,(\d+),0\)/.exec(bass.colour)!.map(Number);
    expect(green).toBeGreaterThan(40);
    expect(green).toBeLessThan(80);
  });

  it('draws the colours the DJ chose', () => {
    const envelopes = steady([200, 255, 0, 0], 2);
    const out: string[] = [];
    envelopes.draw(
      {
        set fillStyle(value: string | CanvasGradient | CanvasPattern) {
          out.push(String(value));
        },
        fillRect: () => undefined,
      } as unknown as CanvasRenderingContext2D,
      { spectrum: { low: '#102030', mid: '#00ff00', high: '#0000ff' } },
      0,
      10,
      10,
    );
    expect(out[0]).toBe('rgb(16,32,48)');
  });

  it('makes a column as high as its slices, mirrored about the centre', () => {
    const quiet = columns(steady([64, 255, 0, 0]))[0];
    const loud = columns(steady([255, 255, 0, 0]))[0];
    expect(loud.height).toBeCloseTo(2 * 100, 0);
    expect(quiet.height).toBeCloseTo(2 * 100 * (64 / 255), 0);
    expect(quiet.y + quiet.height / 2).toBeCloseTo(100, 5);
  });

  it('keeps a line where a column has slices but no sound, and none where it has none', () => {
    const envelopes = new SpectrumEnvelopes(3, 0);
    envelopes.add(0, 0, 0, 0, 0);
    envelopes.add(2, 255, 255, 0, 0);
    envelopes.settle(1, 1, 0);
    const heights = columns(envelopes).map((c) => c.height);
    expect(heights).toHaveLength(2);
    expect(heights[0]).toBeGreaterThanOrEqual(1);
  });

  it('stands a whole track on its bottom edge, scaled to its loudest', () => {
    const envelopes = steady([128, 255, 0, 0]);
    const level = envelopes.stackedLevel();
    expect(level).toBeCloseTo(128 / 255, 2);
    const tops: number[] = [];
    envelopes.drawStack(
      {
        fillStyle: '',
        fillRect: (_x: number, y: number) => tops.push(y),
      } as unknown as CanvasRenderingContext2D,
      SPECTRUM,
      0,
      100,
      100,
      1 / level,
    );
    expect(tops[0]).toBeCloseTo(0, 0);
  });
});

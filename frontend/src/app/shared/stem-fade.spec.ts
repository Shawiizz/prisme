import { StemFade } from './stem-fade';

describe('StemFade', () => {
  beforeEach(() => {
    vi.stubGlobal('matchMedia', () => ({ matches: false }));
  });
  afterEach(() => vi.unstubAllGlobals());

  it('takes a part muted away over a moment, and brings it back', () => {
    const fade = new StemFade();
    expect(fade.follow([true, true], 1000)).toEqual([1, 1]);
    const half = fade.follow([true, false], 1120)[1];
    expect(half).toBeCloseTo(0.5, 6);
    expect(fade.follow([true, false], 1300)).toEqual([1, 0]);
    expect(fade.follow([true, true], 1360)[1]).toBeGreaterThan(0);
    expect(fade.follow([true, true], 1700)).toEqual([1, 1]);
  });

  it('shows a track as its parts are when it comes', () => {
    expect(new StemFade().follow([false, true], 1000)).toEqual([0, 1]);
  });

  it('gives the same shares while no part moves', () => {
    const fade = new StemFade();
    const first = fade.follow([true, false], 1000);
    expect(fade.follow([true, false], 1500)).toBe(first);
  });

  it('goes at once where less motion is asked for', () => {
    vi.stubGlobal('matchMedia', () => ({ matches: true }));
    const fade = new StemFade();
    fade.follow([true, true], 1000);
    expect(fade.follow([true, false], 1006)).toEqual([1, 0]);
  });
});

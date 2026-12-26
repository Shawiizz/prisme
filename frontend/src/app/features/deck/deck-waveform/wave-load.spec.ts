import { Loaded, WaveLoad } from './wave-load';

describe('WaveLoad', () => {
  beforeEach(() => {
    vi.stubGlobal('matchMedia', () => ({ matches: false }));
  });
  afterEach(() => vi.unstubAllGlobals());

  const track = (loadId: number, waveform: unknown = 'audio'): Loaded => ({ loadId, waveform });

  it('shows the track already on the deck as it is', () => {
    const load = new WaveLoad();
    const first = track(1);
    expect(load.follow(first, 1000)).toEqual({ scene: first, height: 1 });
  });

  it('drains the track that leaves, then fills the one loaded', () => {
    const load = new WaveLoad();
    const [first, second] = [track(1), track(2)];
    load.follow(first, 1000);
    const draining = load.follow(second, 1070);
    expect(draining.scene).toBe(first);
    expect(draining.height).toBeCloseTo(0.5, 6);
    expect(load.follow(second, 1140)).toEqual({ scene: second, height: 0 });
    const filling = load.follow(second, 1270);
    expect(filling.scene).toBe(second);
    expect(filling.height).toBeCloseTo(0.5, 6);
    expect(load.follow(second, 1400).height).toBe(1);
  });

  it('fills once the audio is known, and does not start again as it grows', () => {
    const load = new WaveLoad();
    load.follow(null, 1000);
    expect(load.follow(track(1, null), 1500).height).toBe(0);
    expect(load.follow(track(1, 'some'), 1760).height).toBe(1);
    expect(load.follow(track(1, 'more'), 1770).height).toBe(1);
  });

  it('drains a track ejected, and the same one loaded again', () => {
    const load = new WaveLoad();
    const first = track(1);
    load.follow(first, 1000);
    expect(load.follow(track(2), 1070).scene).toBe(first);
    load.settle();
    load.follow(first, 2000);
    expect(load.follow(null, 2070).scene).toBe(first);
    expect(load.follow(null, 2140)).toEqual({ scene: null, height: 0 });
  });

  it('goes on to the last of two loads in a row', () => {
    const load = new WaveLoad();
    const first = track(1);
    load.follow(first, 1000);
    expect(load.follow(track(2), 1070).scene).toBe(first);
    const third = track(3);
    expect(load.follow(third, 1080).scene).toBe(first);
    expect(load.follow(third, 1141).scene).toBe(third);
  });

  it('shows another deck as it is, and all at once where less motion is asked for', () => {
    const load = new WaveLoad();
    load.follow(track(1), 1000);
    load.settle();
    expect(load.follow(track(2), 1010).height).toBe(1);
    vi.stubGlobal('matchMedia', () => ({ matches: true }));
    const calm = new WaveLoad();
    calm.follow(track(1), 1000);
    const second = track(2);
    expect(calm.follow(second, 1010)).toEqual({ scene: second, height: 1 });
  });
});

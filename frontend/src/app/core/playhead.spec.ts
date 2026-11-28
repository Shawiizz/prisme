import { followPlayhead } from './playhead';
import type { DeckStatus } from './models/backend';

function deck(positionS: number, speed: number, loaded = true): DeckStatus {
  return { loaded, positionS, speed } as DeckStatus;
}

describe('followPlayhead', () => {
  it('closes a small gap a share at a time', () => {
    const before = { at: 1000, positionS: 10, speed: 1 };
    // 16 ms later the status is 4 ms behind where the playhead got to
    const next = followPlayhead(before, deck(10.012, 1), 1016)!;
    expect(next.positionS).toBeCloseTo(10.016 - 0.0004, 6);
    expect(next.at).toBe(1016);
  });

  it('takes a jump, a speed change or a new track as reported', () => {
    const before = { at: 1000, positionS: 10, speed: 1 };
    expect(followPlayhead(before, deck(42, 1), 1016)!.positionS).toBe(42);
    expect(followPlayhead(before, deck(10.016, 0.5), 1016)!.positionS).toBe(10.016);
    expect(followPlayhead(null, deck(3, 1), 1016)!.positionS).toBe(3);
  });

  it('stops where it was seen, not a step back, until the stopped track jumps', () => {
    const playing = { at: 1000, positionS: 10, speed: 1 };
    // told 20 ms after it was drawn at 10.02 that it stopped at 10.005
    const stopped = followPlayhead(playing, deck(10.005, 0), 1020)!;
    expect(stopped.positionS).toBeCloseTo(10.02, 6);
    expect(followPlayhead(stopped, deck(10.005, 0), 1050)!.positionS).toBeCloseTo(10.02, 6);
    expect(followPlayhead(stopped, deck(10.01, 0), 1050)!.positionS).toBeCloseTo(10.025, 6);
    expect(followPlayhead(stopped, deck(32, 0), 1050)!.positionS).toBe(32);
    // played again from there, the gap closing as it plays
    const again = followPlayhead(stopped, deck(10.009, 1), 1070)!;
    expect(again.positionS).toBeCloseTo(10.02 + (10.009 - 10.02) * 0.1, 6);
  });

  it('draws nothing without a track', () => {
    expect(followPlayhead({ at: 0, positionS: 1, speed: 1 }, deck(0, 0, false))).toBeNull();
  });
});

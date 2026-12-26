import { PlayheadPath } from './playhead';

/** Instants 10 ms apart told as `path` hears them, `late` ms after each, its page's clock 1000 ms
 * ahead of the backend's. */
function tell(path: PlayheadPath, instants: [number, number, number][], late = (_: number) => 2) {
  instants.forEach(([atMs, positionS, speed], i) =>
    path.tell({ atMs, decks: [[positionS, speed], null] }, 1000 + atMs + late(i)),
  );
}

/** Deck A playing from `atS` over `count` instants after `fromMs`. */
function playing(fromMs: number, atS: number, count: number): [number, number, number][] {
  return Array.from({ length: count }, (_, i) => [fromMs + 10 * i, atS + 0.01 * i, 1]);
}

describe('PlayheadPath', () => {
  it('moves evenly however unevenly the instants come', () => {
    const path = new PlayheadPath();
    const instants = playing(0, 5, 100);
    const drawn: number[] = [];
    let next = 0;
    const comes = instants.map(([atMs], i) => 1000 + atMs + [1, 7, 3, 5][i % 4]);
    for (let now = 1000; now < 1950; now += 6) {
      while (next < instants.length && comes[next] <= now) {
        const [atMs, positionS, speed] = instants[next];
        path.tell({ atMs, decks: [[positionS, speed]] }, comes[next++]);
      }
      if (now > 1400) drawn.push(path.at(0, now)!);
    }
    const steps = drawn.slice(1).map((at, i) => at - drawn[i]);
    expect(Math.min(...steps)).toBeGreaterThan(0.0059);
    expect(Math.max(...steps)).toBeLessThan(0.0061);
  });

  it('stops where the track stops and sets off from there, never a step back', () => {
    const path = new PlayheadPath();
    const drawn: number[] = [];
    const instants: [number, number, number][] = [
      ...playing(0, 5, 40),
      [400, 5.396, 0],
      [900, 5.396, 0],
      [910, 5.4, 1],
      ...playing(920, 5.41, 20),
    ];
    let next = 0;
    for (let now = 1000; now < 2130; now += 6) {
      while (next < instants.length && 1000 + instants[next][0] + 4 <= now) {
        const [atMs, positionS, speed] = instants[next++];
        path.tell({ atMs, decks: [[positionS, speed]] }, 1000 + atMs + 4);
      }
      const at = path.at(0, now);
      if (at !== null) drawn.push(at);
    }
    expect(drawn.slice(1).every((at, i) => at >= drawn[i])).toBe(true);
    expect(drawn.filter((at) => at === 5.396).length).toBeGreaterThan(70);
    expect(Math.max(...drawn.slice(1).map((at, i) => at - drawn[i]))).toBeLessThan(0.007);
  });

  it('follows a scratch of a deck stopped, whose speed is none', () => {
    const path = new PlayheadPath();
    const hand = (ms: number) => 5 + 0.25 * Math.sin((ms / 1000) * 2 * Math.PI * 1.5);
    tell(
      path,
      Array.from({ length: 100 }, (_, i) => [10 * i, hand(10 * i), 0]),
    );
    const late = Array.from({ length: 80 }, (_, i) => path.at(0, 1900 + i)! - hand(880 + i));
    expect(Math.max(...late.map(Math.abs))).toBeLessThan(0.05);
    const steps = Array.from(
      { length: 80 },
      (_, i) => path.at(0, 1901 + i)! - path.at(0, 1900 + i)!,
    );
    expect(Math.max(...steps.map(Math.abs))).toBeLessThan(0.003);
  });

  it('jumps at once to a cue, not through what is between', () => {
    const path = new PlayheadPath();
    tell(path, [...playing(0, 5, 20), ...playing(200, 42, 20)]);
    const drawn = Array.from({ length: 100 }, (_, i) => path.at(0, 1300 + i)!);
    expect(drawn.every((at) => at < 5.3 || at >= 42)).toBe(true);
  });

  it('moves on a moment by itself once nothing is told, then waits', () => {
    const path = new PlayheadPath();
    tell(path, playing(0, 5, 20));
    expect(path.at(0, 1300)).toBeGreaterThan(5.22);
    expect(path.at(0, 9000)).toBeCloseTo(5.29, 6);
  });

  it('has no playhead without a track, nor before anything is told', () => {
    const path = new PlayheadPath();
    expect(path.at(0, 0)).toBeNull();
    tell(path, playing(0, 5, 3));
    expect(path.at(1, 1010)).toBeNull();
  });
});

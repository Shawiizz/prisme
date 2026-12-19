import { TestBed } from '@angular/core/testing';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { EngineService } from './engine.service';
import { StemActivityService } from './stem-activity.service';
import type { Separation, TrackInfo } from '../models/backend';

const track = (loadId: number, separation: Separation, partial = false) =>
  ({ loadId, separation, partial }) as unknown as TrackInfo;

/** What `stem_cover` answers: the parts, the slices of the track, the stretches separated. */
function cover(count: number, total: number, ...ranges: [number, number][]): ArrayBuffer {
  const bytes = new ArrayBuffer(5 + 8 * ranges.length);
  const view = new DataView(bytes);
  view.setUint8(0, count);
  view.setUint32(1, total, true);
  ranges.forEach(([from, to], i) => {
    view.setUint32(5 + 8 * i, from, true);
    view.setUint32(9 + 8 * i, to, true);
  });
  return bytes;
}

/** What `stem_rows` answers over `from` to `to`: slice k of part p holds 10 p + k. */
function rows(count: number, from: number, to: number): ArrayBuffer {
  const bytes = new Uint8Array(count * (to - from));
  for (let p = 0; p < count; p++)
    for (let k = from; k < to; k++) bytes[p * (to - from) + k - from] = 10 * p + k;
  return bytes.buffer;
}

const settle = () => vi.advanceTimersByTimeAsync(0);

describe('StemActivityService', () => {
  let separated: [number, number][];
  let asked: string[];
  beforeEach(() => {
    vi.useFakeTimers();
    separated = [[0, 3]];
    asked = [];
    mockIPC((command, args) => {
      const { from, to, fine } = args as { from: number; to: number; fine: boolean };
      asked.push(
        `${command}${command === 'stem_rows' ? ` ${from}-${to}` : ''}${fine ? ' fine' : ''}`,
      );
      if (command === 'stem_cover') return cover(2, 6, ...separated);
      if (command === 'stem_rows') return rows(2, from, to);
      return undefined;
    });
  });
  afterEach(() => {
    clearMocks();
    vi.useRealTimers();
  });

  it('reads what is separated of a track as it goes, then the rest, and stops when it is through', async () => {
    const activity = TestBed.inject(StemActivityService);
    const engine = TestBed.inject(EngineService);
    engine.tracks.set([track(1, 'vocals', true), null]);
    TestBed.tick();
    await settle();
    expect(activity.of(0)?.parts.map((part) => [...part])).toEqual([
      [0, 1, 2, 0, 0, 0],
      [10, 11, 12, 0, 0, 0],
    ]);
    expect([...activity.of(0)!.covered!]).toEqual([1, 1, 1, 0, 0, 0]);
    expect(activity.of(1)).toBeNull();

    separated = [[0, 5]];
    await vi.advanceTimersByTimeAsync(1000);
    expect(asked.at(-1)).toBe('stem_rows 3-5');
    expect([...activity.of(0)!.covered!]).toEqual([1, 1, 1, 1, 1, 0]);

    separated = [[0, 6]];
    engine.tracks.set([track(1, 'vocals', false), null]);
    TestBed.tick();
    await settle();
    const whole = activity.of(0)!;
    expect(whole.covered).toBeNull();
    expect([...whole.parts[1]]).toEqual([10, 11, 12, 13, 14, 15]);
    const count = asked.length;
    await vi.advanceTimersByTimeAsync(5000);
    expect(asked.length).toBe(count);
  });

  it('changes the rows each time more is read, and not for what is read already', async () => {
    const activity = TestBed.inject(StemActivityService);
    const engine = TestBed.inject(EngineService);
    engine.tracks.set([track(1, 'vocals', true), null]);
    TestBed.tick();
    await settle();
    const first = activity.of(0)!;
    await vi.advanceTimersByTimeAsync(1000);
    expect(activity.of(0)).toBe(first);
    separated = [[0, 4]];
    await vi.advanceTimersByTimeAsync(1000);
    expect(activity.of(0)!.revision).toBeGreaterThan(first.revision);
  });

  it('starts again when the stems of the deck change, and has nothing for a track alone', async () => {
    const activity = TestBed.inject(StemActivityService);
    const engine = TestBed.inject(EngineService);
    engine.tracks.set([track(1, 'vocals'), null]);
    TestBed.tick();
    await settle();
    expect(activity.of(0)).not.toBeNull();
    engine.tracks.set([track(1, 'full'), null]);
    TestBed.tick();
    expect(activity.of(0)).toBeNull();
    engine.tracks.set([null, null]);
    TestBed.tick();
    expect(activity.of(0)).toBeNull();
  });
});

import type { BufferSize } from '../../core/models/backend';
import { reactivitySteps } from './connections-device';

/** The periods at 48 kHz of each number of frames. */
const periods = (...frames: number[]): BufferSize[] =>
  frames.map((n) => ({ frames: n, ms: (n * 1000) / 48000 }));

const framesOf = (sizes: BufferSize[]) =>
  reactivitySteps(sizes).map((s) => [s.kind, s.size.frames]);

describe('the steps of responsiveness', () => {
  it('take the periods nearest to 3, 6 and 12 ms', () => {
    expect(framesOf(periods(32, 64, 128, 256, 512, 1024, 2048))).toEqual([
      ['fast', 128],
      ['balanced', 256],
      ['stable', 512],
    ]);
  });

  it('follow the periods a card has, where it has not these', () => {
    expect(framesOf(periods(144, 256, 512, 1024))).toEqual([
      ['fast', 144],
      ['balanced', 256],
      ['stable', 512],
    ]);
  });

  it('are its shortest, its middle one and its longest where they do not tell three apart', () => {
    expect(framesOf(periods(512, 1024, 2048))).toEqual([
      ['fast', 512],
      ['balanced', 1024],
      ['stable', 2048],
    ]);
    expect(framesOf(periods(512, 640, 1024, 2048))).toEqual([
      ['fast', 512],
      ['balanced', 640],
      ['stable', 2048],
    ]);
  });

  it('are two for two periods and none for fewer', () => {
    expect(framesOf(periods(1024, 256))).toEqual([
      ['fast', 256],
      ['stable', 1024],
    ]);
    expect(framesOf(periods(256))).toEqual([]);
    expect(framesOf([])).toEqual([]);
  });
});

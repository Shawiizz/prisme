import { palette } from '../../../shared/palette';
import { barNumber, OverlayPainter } from './waveform-overlay';
import type { LoopStatus } from '../../../core/models/backend';

describe('OverlayPainter', () => {
  it('draws the edge of the loop its jog wheel moves as a bar, the other as a tab', () => {
    const drawn: number[][] = [];
    const ctx = { fillRect: (...rect: number[]) => drawn.push(rect) };
    const loop: LoopStatus = {
      startS: 2,
      endS: 4,
      active: true,
      loopInS: null,
      adjusted: 'out',
    };
    new OverlayPainter(palette()).drawLoopTabs(ctx as unknown as CanvasRenderingContext2D, loop, {
      fromS: 0,
      spanS: 10,
      width: 1000,
      height: 80,
      ratio: 1,
    });
    expect(drawn).toEqual([
      [200, 15, 6, 14],
      [394, 15, 6, 14],
      [394, 0, 6, 80],
    ]);
  });
});

describe('barNumber', () => {
  it('counts the bars from bar 1 on the grid’s first beat, and down before it', () => {
    expect([0, 3, 4, 7, 8].map((n) => barNumber(n, 4))).toEqual([1, 1, 2, 2, 3]);
    expect([-1, -4, -5, -8].map((n) => barNumber(n, 4))).toEqual([-1, -1, -2, -2]);
  });
});

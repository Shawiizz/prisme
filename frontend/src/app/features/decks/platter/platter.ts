import {
  Component,
  computed,
  DestroyRef,
  ElementRef,
  inject,
  input,
  viewChild,
} from '@angular/core';
import { EngineService } from '../../../core/services/engine.service';
import { fitToDevicePixels, forgetCanvas } from '../../../shared/device-pixels';
import { everyFrame, Showing } from '../../../shared/frames';
import { palette } from '../../../shared/palette';

/** A record at 33⅓ turns a minute, in turns a second. */
const TURNS_PER_S = 100 / 180;
/** The steps of a turn: finer than a device pixel along the largest ring. */
const STEPS = 2048;
/** The width of the ring, a share of the platter's, never under `LEAST_RING_PX` (CSS px), and its
 * gap, a share of the turn. */
const RING = 0.026;
const LEAST_RING_PX = 2;
const GAP = 0.07;

/** Where the gap of the ring is with the track at `positionS`, in steps from the top. */
export function gapStep(positionS: number): number {
  const turns = positionS * TURNS_PER_S;
  return Math.round((turns - Math.floor(turns)) * STEPS) % STEPS;
}

/**
 * A deck's platter: a ring with a gap that turns as a record does, with the track, pushed,
 * scratched or played backwards too; whole and dark without a track. Drawn on a canvas: turned as
 * an element, it had the browser put the whole page together again with every frame.
 */
@Component({
  selector: 'app-platter',
  template: '<canvas #canvas></canvas>',
  styles: `
    :host,
    canvas {
      display: block;
      width: 100%;
      height: 100%;
    }
  `,
})
export class Platter {
  readonly deck = input.required<number>();

  private readonly engine = inject(EngineService);
  private readonly canvas = viewChild.required<ElementRef<HTMLCanvasElement>>('canvas');
  private readonly loaded = computed(() => !!this.engine.tracks()[this.deck()]);
  private readonly showing = new Showing();
  private readonly redraw = () => this.draw();

  constructor() {
    everyFrame(this.redraw);
    inject(DestroyRef).onDestroy(() => forgetCanvas(this.canvas().nativeElement));
  }

  private draw() {
    const canvas = this.canvas().nativeElement;
    const { width, height } = fitToDevicePixels(canvas, this.redraw);
    const colours = palette();
    const step = this.loaded() ? gapStep(this.engine.livePosition(this.deck()) ?? 0) : null;
    this.showing.start().with(colours).with(width).with(height).with(step);
    if (!this.showing.isNew()) return;
    const ctx = canvas.getContext('2d');
    if (!ctx) return;
    const across = Math.min(width, height);
    const line = Math.max(RING * across, LEAST_RING_PX * (window.devicePixelRatio || 1));
    const radius = Math.max((across - line) / 2 - 1, 0);
    const turn = 2 * Math.PI;
    const from = step === null ? 0 : turn * (step / STEPS - 0.25 + GAP / 2);
    ctx.clearRect(0, 0, width, height);
    ctx.lineWidth = line;
    ctx.strokeStyle = step === null ? colours.line2 : colours.text;
    ctx.beginPath();
    ctx.arc(width / 2, height / 2, radius, from, from + turn * (step === null ? 1 : 1 - GAP));
    ctx.stroke();
  }
}

import { Component, computed, effect, ElementRef, inject, input, viewChild } from '@angular/core';
import { EngineService } from '../../../core/services/engine.service';
import { fitToDevicePixels, forgetCanvas } from '../../../shared/device-pixels';
import { meterSegments, type Segment } from '../../../shared/meter';
import { palette, paletteVersion } from '../../../shared/palette';

/** Segments of the level. */
const SEGMENTS = 28;

/**
 * The level of a deck's channel: segments from the bottom up, green, amber near the top, then
 * red. Drawn on a canvas: as elements, those of four decks had the browser paint the mixer again
 * at every status.
 */
@Component({
  selector: 'app-channel-level',
  template: '<canvas #canvas></canvas>',
  styles: `
    :host {
      position: relative;
      display: block;
    }
    canvas {
      position: absolute;
      inset: 0;
      width: 100%;
      height: 100%;
    }
  `,
  host: { 'aria-hidden': 'true' },
})
export class ChannelLevel {
  readonly deck = input.required<number>();

  private readonly engine = inject(EngineService);
  private readonly canvas = viewChild.required<ElementRef<HTMLCanvasElement>>('canvas');
  private readonly peak = computed(() => this.engine.status()?.meters.decks[this.deck()]);
  private readonly segments = meterSegments(() => this.peak(), SEGMENTS);

  constructor() {
    effect((onCleanup) => {
      const canvas = this.canvas().nativeElement;
      onCleanup(() => forgetCanvas(canvas));
    });
    effect(() => {
      paletteVersion();
      this.draw(this.canvas().nativeElement, this.segments());
    });
  }

  /** Drawn again where the canvas changes its size. */
  private draw(canvas: HTMLCanvasElement, segments: readonly Segment[]) {
    const ctx = canvas.getContext('2d');
    if (!ctx) return;
    const { width, height } = fitToDevicePixels(canvas, () => this.draw(canvas, this.segments()));
    const { raise2, ok, warn, bar } = palette();
    const colours = { '': raise2, 'is-lit': ok, 'is-hot': warn, 'is-clip': bar };
    const gap = Math.max(Math.round(window.devicePixelRatio || 1), 1);
    const edge = (i: number) => Math.round((height + gap) * (1 - i / segments.length));
    ctx.clearRect(0, 0, width, height);
    segments.forEach((segment, i) => {
      ctx.fillStyle = colours[segment];
      ctx.fillRect(0, edge(i + 1), width, edge(i) - edge(i + 1) - gap);
    });
  }
}

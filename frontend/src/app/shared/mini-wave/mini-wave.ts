import { Component, ElementRef, computed, effect, inject, input, viewChild } from '@angular/core';
import { OVERVIEW_POINTS, OverviewService } from '../../core/services/overview.service';
import { drawOnceLaidOut, fitToDevicePixels, forgetCanvas } from '../device-pixels';
import { palette, paletteVersion } from '../palette';
import { OVERVIEW_PEAK } from '../wave-bands';
import { Silhouettes } from '../wave-blend';

/** The overview waveform of a track of the library, small, in the colours of the decks'. */
@Component({
  selector: 'app-mini-wave',
  template: '<canvas #canvas></canvas>',
  styles: `
    :host {
      display: block;
      min-width: 0;
    }
    canvas {
      display: block;
      width: 100%;
      height: 100%;
    }
  `,
})
export class MiniWave {
  readonly path = input.required<string>();

  private readonly overviews = inject(OverviewService);
  private readonly canvas = viewChild.required<ElementRef<HTMLCanvasElement>>('canvas');
  private readonly overview = computed(() => this.overviews.of(this.path())());

  constructor() {
    effect((onCleanup) => {
      const canvas = this.canvas().nativeElement;
      const overview = this.overview();
      paletteVersion();
      drawOnceLaidOut(canvas, () => this.draw(canvas, overview));
      onCleanup(() => forgetCanvas(canvas));
    });
    effect(() => {
      if (this.overview() === null) this.overviews.retry(this.path());
    });
  }

  /** Drawn again where the canvas changes its size. */
  private draw(canvas: HTMLCanvasElement, overview: Uint8Array | null) {
    const { width, height } = fitToDevicePixels(canvas, () => this.draw(canvas, overview));
    // drawn once: in the page's own picture, not a layer apart for the screen to put together with
    // the others, one a row
    const ctx = canvas.getContext('2d', { willReadFrequently: true });
    if (!ctx || width === 0 || height === 0) return;
    ctx.clearRect(0, 0, width, height);
    if (!overview) return;
    const colours = palette();
    const envelopes = new Silhouettes(width, 0, null, colours.style);
    for (let x = 0; x < width; x++) {
      const first = Math.floor((x / width) * OVERVIEW_POINTS);
      const last = Math.max(first + 1, Math.floor(((x + 1) / width) * OVERVIEW_POINTS));
      for (let i = first; i < Math.min(last, OVERVIEW_POINTS); i++) {
        const at = i * 4;
        envelopes.add(x, overview[at], overview[at + 1], overview[at + 2], overview[at + 3]);
      }
    }
    envelopes.settle(window.devicePixelRatio || 1, width / OVERVIEW_POINTS, OVERVIEW_PEAK);
    const loudest = envelopes.stackedLevel();
    if (loudest === 0) return;
    envelopes.drawStack(ctx, colours, height, height - 0.5, 1 / loudest);
  }
}

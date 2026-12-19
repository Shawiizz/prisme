import { Component, ElementRef, effect, input, viewChild } from '@angular/core';
import type { WaveStyle } from '../../../core/models/backend';
import { fitToDevicePixels, forgetCanvas } from '../../../shared/device-pixels';
import { palette, paletteVersion } from '../../../shared/palette';
import { Silhouettes } from '../../../shared/wave-blend';

const POINTS = 240;

/** A track's overview made up: a quiet start, a drop, a break, a drop again, an outro; what
 * the colour of each point holds of the bass, the mids and the highs follows its section. */
function sample(i: number): [number, number, number, number] {
  const at = i / POINTS;
  const beat = 0.5 + 0.5 * Math.sin(i * 1.9);
  const sections = [
    { to: 0.12, level: 0.35, mix: [0.1, 0.35, 0.9] },
    { to: 0.4, level: 0.95, mix: [1, 0.3, 0.15] },
    { to: 0.55, level: 0.45, mix: [0.15, 0.9, 0.35] },
    { to: 0.88, level: 1, mix: [1, 0.35, 0.2] },
    { to: 1, level: 0.3, mix: [0.2, 0.3, 0.9] },
  ];
  const section = sections.find((s) => at < s.to) ?? sections[sections.length - 1];
  const level = section.level * (0.85 + 0.15 * beat);
  const [low, mid, high] = section.mix.map((m, k) =>
    Math.min(1, m * (0.9 + 0.1 * Math.sin(i * (0.7 + k)))),
  );
  return [
    Math.round(255 * level),
    Math.round(255 * low),
    Math.round(255 * mid),
    Math.round(255 * high),
  ];
}

/** A made-up whole-track strip in a style of the waveforms, in the colours the DJ chose. */
@Component({
  selector: 'app-wave-sample',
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
export class WaveSample {
  readonly style = input.required<WaveStyle>();
  private readonly canvas = viewChild.required<ElementRef<HTMLCanvasElement>>('canvas');

  constructor() {
    effect((onCleanup) => {
      const canvas = this.canvas().nativeElement;
      paletteVersion();
      this.draw(canvas, this.style());
      onCleanup(() => forgetCanvas(canvas));
    });
  }

  private draw(canvas: HTMLCanvasElement, style: WaveStyle) {
    const { width, height } = fitToDevicePixels(canvas, () => this.draw(canvas, style));
    const ctx = canvas.getContext('2d');
    if (!ctx || width === 0 || height === 0) return;
    ctx.clearRect(0, 0, width, height);
    const envelopes = new Silhouettes(width, 0, null, style);
    for (let x = 0; x < width; x++) {
      const first = Math.floor((x / width) * POINTS);
      const last = Math.max(first + 1, Math.floor(((x + 1) / width) * POINTS));
      for (let i = first; i < Math.min(last, POINTS); i++) envelopes.add(x, ...sample(i));
    }
    envelopes.settle(window.devicePixelRatio || 1, width / (2 * POINTS), 0.1);
    const loudest = envelopes.stackedLevel();
    if (loudest === 0) return;
    envelopes.drawStack(ctx, palette(), height, height - 0.5, 1 / loudest);
  }
}

import { STEM_TOKENS } from './stem-parts';
import { signal } from '@angular/core';
import type { GridLines, StemPart, WaveStyle } from '../core/models/backend';

/** The tokens of the design system (tokens.css) a canvas paints with. */
export interface Palette {
  /** The bands of the music, as the waveforms draw them. */
  low: string;
  mid: string;
  high: string;
  /** How the waveforms are drawn, and the three colours of the spectrum of the Prisme style. */
  style: WaveStyle;
  spectrum: { low: string; mid: string; high: string };
  /** How wide the lines of the beat grid are. */
  gridLines: GridLines;
  /** The parts of a separated track, as the waveforms draw them. */
  stems: Record<StemPart, string>;
  light: string;
  onLight: string;
  veil: string;
  void: string;
  base: string;
  line: string;
  line2: string;
  text: string;
  text2: string;
  text3: string;
  /** The segments of a level: off, lit, near the top (red at it, as `bar`). */
  raise2: string;
  ok: string;
  warn: string;
  /** The first beat of a bar on the beat grid. */
  bar: string;
  mono: string;
  /** The glyphs over a tag's colour. */
  onTag: string;
}

let read: Palette | null = null;

/** The palette of the theme shown, read from the page when first painted with: another
 * object once the theme changed, which a painter tells its drawings apart by. */
export function palette(): Palette {
  if (read) return read;
  const style = getComputedStyle(document.documentElement);
  const token = (name: string) => style.getPropertyValue(name).trim();
  read = {
    low: token('--pr-wave-low'),
    mid: token('--pr-wave-mid'),
    high: token('--pr-wave-high'),
    style: document.documentElement.dataset['waveStyle'] === 'prisme' ? 'prisme' : 'rekordbox',
    spectrum: {
      low: token('--pr-spectrum-low'),
      mid: token('--pr-spectrum-mid'),
      high: token('--pr-spectrum-high'),
    },
    gridLines: (document.documentElement.dataset['gridLines'] as GridLines | undefined) ?? 'medium',
    stems: Object.fromEntries(
      Object.entries(STEM_TOKENS).map(([part, name]) => [part, token(name)]),
    ) as Record<StemPart, string>,
    light: token('--pr-light'),
    onLight: token('--pr-on-light'),
    veil: token('--pr-light-veil'),
    void: token('--pr-void'),
    base: token('--pr-base'),
    line: token('--pr-line'),
    line2: token('--pr-line-2'),
    text: token('--pr-text'),
    text2: token('--pr-text-2'),
    text3: token('--pr-text-3'),
    raise2: token('--pr-raise-2'),
    ok: token('--pr-ok'),
    warn: token('--pr-warn'),
    bar: token('--pr-alert'),
    mono: token('--pr-font-mono'),
    onTag: token('--pr-on-tag'),
  };
  return read;
}

/** Counts the palettes forgotten: what is drawn once, not as it plays, is drawn again. */
export const paletteVersion = signal(0);

/** The theme or the look of the waveforms changed: the palette is read again at the next
 * paint. */
export function forgetPalette() {
  read = null;
  paletteVersion.update((n) => n + 1);
}

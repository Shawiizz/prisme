/** The tokens of the design system (tokens.css) a canvas paints with. */
export interface Palette {
  low: string;
  high: string;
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
  /** The first beat of a bar on the beat grid. */
  bar: string;
  mono: string;
  /** The glyphs over a tag's colour. */
  onTag: string;
  /** How bright the colours of the music are drawn (1: as they are). */
  waveShade: number;
}

let read: Palette | null = null;

/** The palette of the theme shown, read from the page when first painted with: another
 * object once the theme changed, which a painter tells its drawings apart by. */
export function palette(): Palette {
  if (read) return read;
  const style = getComputedStyle(document.documentElement);
  const token = (name: string) => style.getPropertyValue(name).trim();
  read = {
    low: token('--pr-f-low'),
    high: token('--pr-f-high'),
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
    bar: token('--pr-alert'),
    mono: token('--pr-font-mono'),
    onTag: token('--pr-on-tag'),
    waveShade: Number(token('--pr-wave-shade')) || 1,
  };
  return read;
}

/** The theme changed: the palette is read again at the next paint. */
export function forgetPalette() {
  read = null;
}

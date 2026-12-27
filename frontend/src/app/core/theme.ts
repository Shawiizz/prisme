import { forgetPalette } from '../shared/palette';
import type { Theme, WaveColours, WaveformLook } from './models/backend';

const SYSTEM_LIGHT = '(prefers-color-scheme: light)';

let chosen: Theme | null = null;
/** The system's light or dark, followed while the theme is the system's. */
let following: MediaQueryList | null = null;

/** Shows the interface in `theme`: the page's colours at once, the canvases' at their next
 * paint; the system's theme followed as it changes. */
export function showTheme(theme: Theme) {
  if (theme === chosen) return;
  chosen = theme;
  following?.removeEventListener('change', apply);
  following =
    theme === 'system' && typeof matchMedia === 'function' ? matchMedia(SYSTEM_LIGHT) : null;
  following?.addEventListener('change', apply);
  apply();
}

function apply() {
  const shown = chosen === 'system' ? (following?.matches ? 'light' : 'dark') : chosen;
  document.documentElement.dataset['theme'] = shown ?? 'dark';
  forgetPalette();
}

/** The tokens of the colours the DJ chose for the bands of a waveform, in the style's order. */
const WAVE_TOKENS = {
  rekordbox: ['--pr-wave-low', '--pr-wave-mid', '--pr-wave-high'],
  prisme: ['--pr-spectrum-low', '--pr-spectrum-mid', '--pr-spectrum-high'],
} as const;

let shownLook = '';

/** Shows the waveforms in `look`: its style, the width of its beat grid's lines, and the colours
 * chosen for the bands over the theme's; the canvases at their next paint. A look already shown is
 * left alone: the preferences come back with every change of the decks, and the canvases would be
 * drawn again each time. */
export function showWaveformLook(look: WaveformLook) {
  const key = JSON.stringify(look);
  if (key === shownLook) return;
  shownLook = key;
  const root = document.documentElement;
  root.dataset['waveStyle'] = look.style;
  root.dataset['gridLines'] = look.gridLines;
  for (const style of ['rekordbox', 'prisme'] as const) {
    const chosen: WaveColours = look[style];
    [chosen.low, chosen.mid, chosen.high].forEach((colour, band) => {
      const token = WAVE_TOKENS[style][band];
      if (colour) root.style.setProperty(token, colour);
      else root.style.removeProperty(token);
    });
  }
  forgetPalette();
}

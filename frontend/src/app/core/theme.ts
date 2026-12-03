import { forgetPalette } from '../shared/palette';
import type { Theme } from './models/backend';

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

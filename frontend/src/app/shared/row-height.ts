import { signal } from '@angular/core';

/** The height of a row of the library's lists, in CSS pixels, before it is fitted. */
const ROW = 29;

/** `ROW` fitted to whole device pixels: at 110 % or 125 %, 29 CSS pixels fall between device
 * pixels, the rows then a pixel taller or shorter one after the other and their lines drawn
 * sharp or blurred in turn. */
function fitted(): number {
  const ratio = window.devicePixelRatio || 1;
  return Math.round(ROW * ratio) / ratio;
}

/** The height of a row of the library's lists, fitted to the screen the window is on, as
 * `--pr-row` gives it to the page: again when the window goes to a screen of another scale. */
export const rowHeight = signal(fitted());

function follow() {
  const height = fitted();
  rowHeight.set(height);
  document.documentElement.style.setProperty('--pr-row', `${height}px`);
  // the scale this one is at changing: the window on another screen, or the scale changed
  matchMedia(`(resolution: ${window.devicePixelRatio}dppx)`).addEventListener('change', follow, {
    once: true,
  });
}
follow();

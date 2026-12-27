/** The keys that move the focus. */
const MOVING = new Set(['Tab', 'ArrowUp', 'ArrowDown', 'ArrowLeft', 'ArrowRight']);

/**
 * The focus shown only once the keyboard moved it, as on the desktop (`html.pointing` hides its
 * ring): a press of the mouse or of a finger hides it, a key held as the focus moves shows it
 * again. A key alone does not: an arrow goes down the library, and what was last clicked keeps the
 * focus meanwhile. Left to itself, the browser shows the ring there, and after a shortcut or once
 * the window came back to the front too.
 */
export function showFocusFromKeysOnly() {
  const root = document.documentElement;
  const options = { capture: true, passive: true };
  let moving = false;
  root.classList.add('pointing');
  document.addEventListener(
    'pointerdown',
    () => {
      moving = false;
      root.classList.add('pointing');
    },
    options,
  );
  document.addEventListener('keydown', ({ key }) => (moving = MOVING.has(key)), options);
  document.addEventListener('keyup', () => (moving = false), options);
  document.addEventListener(
    'focusin',
    () => {
      if (moving) root.classList.remove('pointing');
    },
    options,
  );
}

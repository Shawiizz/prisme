/** The keys that move the focus: once one is pressed, the focus shows again. */
const MOVING = new Set(['Tab', 'ArrowUp', 'ArrowDown', 'ArrowLeft', 'ArrowRight']);

/**
 * The focus shown only while the keyboard moves it, as on the desktop: a press of the mouse or
 * of a finger hides its ring (`html.pointing`), a key that moves it shows it again. Left to
 * itself, the browser shows the ring after a press now and then: once the window was
 * maximized or came back to the front, or after a shortcut was pressed.
 */
export function showFocusFromKeysOnly() {
  const root = document.documentElement;
  document.addEventListener('pointerdown', () => root.classList.add('pointing'), {
    capture: true,
    passive: true,
  });
  document.addEventListener(
    'keydown',
    (event) => {
      if (MOVING.has(event.key)) root.classList.remove('pointing');
    },
    { capture: true, passive: true },
  );
}

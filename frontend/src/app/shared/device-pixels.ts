/** The exact size, in device pixels, of the canvases fitted: the box the browser paints each
 * one in, so that a backing store of that size is drawn pixel for pixel, never resampled
 * (at 125 % or 150 %, CSS pixels times the ratio fall between device pixels). */
const sizes = new WeakMap<Element, { width: number; height: number }>();
/** What draws each canvas fitted. */
const redraws = new WeakMap<Element, () => void>();
let observer: ResizeObserver | null = null;
const observing = () => (observer ??= new ResizeObserver(resized));

function resized(entries: ResizeObserverEntry[]) {
  const due = new Set<() => void>();
  for (const entry of entries) {
    const box = entry.devicePixelContentBoxSize?.[0];
    sizes.set(
      entry.target,
      box ? { width: box.inlineSize, height: box.blockSize } : estimated(entry.target),
    );
    const redraw = redraws.get(entry.target);
    if (redraw) due.add(redraw);
  }
  // told between the layout and the paint: drawn again now, a canvas that grows or shrinks
  // never shows its last drawing stretched, nor a blank
  for (const redraw of due) redraw();
}

/** The size of `element` in device pixels as its CSS size gives it: what a browser that
 * does not tell the exact one (Safari's engine) is asked. */
function estimated(element: Element): { width: number; height: number } {
  const ratio = window.devicePixelRatio || 1;
  const rect = element.getBoundingClientRect();
  return {
    width: Math.max(1, Math.round(rect.width * ratio)),
    height: Math.max(1, Math.round(rect.height * ratio)),
  };
}

/** Has `redraw` draw `canvas` once the browser has laid the page out, before it paints it, and
 * again whenever its size changes. Many canvases that come at once cost one layout, where the
 * size `fitToDevicePixels` estimates for each lays the page out again. */
export function drawOnceLaidOut(canvas: HTMLCanvasElement, redraw: () => void) {
  redraws.set(canvas, redraw);
  follow(canvas);
}

function follow(canvas: HTMLCanvasElement) {
  try {
    observing().observe(canvas, { box: 'device-pixel-content-box' });
  } catch {
    // a browser without that box: its changes of size are followed all the same
    observing().observe(canvas);
  }
}

/** Sets the backing store of `canvas` to its size in device pixels and returns it; the size
 * is estimated until the browser first reports it. Once the size changes, `redraw` draws the
 * canvas again before the frame is painted. */
export function fitToDevicePixels(
  canvas: HTMLCanvasElement,
  redraw: () => void,
): { width: number; height: number } {
  let size = sizes.get(canvas);
  if (!size) {
    follow(canvas);
    size = estimated(canvas);
    sizes.set(canvas, size);
    redraws.set(canvas, redraw);
  }
  if (canvas.width !== size.width || canvas.height !== size.height) {
    canvas.width = size.width;
    canvas.height = size.height;
  }
  return size;
}

/** Stops following `canvas`, gone from the page. */
export function forgetCanvas(canvas: HTMLCanvasElement) {
  observer?.unobserve(canvas);
  sizes.delete(canvas);
  redraws.delete(canvas);
}

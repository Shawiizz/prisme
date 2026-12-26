/** How long the waveform of a track that leaves the deck takes to drain, and that of the one
 * loaded to fill (ms). */
const DRAIN_MS = 140;
const FILL_MS = 260;

/** A track on a deck as its waveform shows it: which load of it, and its audio once known. */
export interface Loaded {
  loadId: number;
  waveform: unknown;
}

/** What to draw, and how high its audio stands, from 0 (flat) to 1. */
export interface Filled<T> {
  scene: T | null;
  height: number;
}

/**
 * Shows a load on a deck: the waveform there drains as it was last shown, then the new one fills,
 * once its audio is known; at once where the system asks for less motion.
 */
export class WaveLoad<T extends Loaded> {
  private loadId: number | null | undefined;
  private shown: T | null = null;
  private leaving = false;
  private level = 0;
  private seenAt = 0;
  private readonly calm = matchMedia('(prefers-reduced-motion: reduce)');

  /** What comes next is shown as it is: another deck, or a view shown again. */
  settle() {
    this.loadId = undefined;
  }

  /** What to draw at `now` for `scene`, the track on the deck (none: `null`). */
  follow(scene: T | null, now = performance.now()): Filled<T> {
    const passed = Math.max(now - this.seenAt, 0);
    this.seenAt = now;
    const loadId = scene?.loadId ?? null;
    if (this.loadId === undefined || this.calm.matches) {
      this.leaving = false;
      this.level = scene?.waveform ? 1 : 0;
    } else if (this.loadId !== loadId) {
      this.leaving = true;
    }
    this.loadId = loadId;
    if (this.leaving) {
      this.level = Math.max(this.level - passed / DRAIN_MS, 0);
      this.leaving = this.level > 0;
    } else if (scene?.waveform) {
      this.level = Math.min(this.level + passed / FILL_MS, 1);
    }
    if (!this.leaving) this.shown = scene;
    return { scene: this.shown, height: this.level * this.level * (3 - 2 * this.level) };
  }
}

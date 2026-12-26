/** How long a part takes to go from the waveform, or to come back (ms). */
const FADE_MS = 240;

/**
 * How much of each part of a separated track the waveform shows, from 0 (muted) to 1 (heard): a
 * part muted or heard again goes there over a moment, or at once where the system asks for less
 * motion.
 */
export class StemFade {
  private gone: number[] = [];
  private shown: readonly number[] = [];
  private seenAt = 0;
  private readonly calm = matchMedia('(prefers-reduced-motion: reduce)');

  /** The shares shown at `now`, the parts `heard` or not: the same array while none moves. */
  follow(heard: readonly boolean[], now = performance.now()): readonly number[] {
    const atOnce = heard.length !== this.gone.length || this.calm.matches;
    const step = atOnce ? 1 : Math.max(now - this.seenAt, 0) / FADE_MS;
    this.seenAt = now;
    const gone = heard.map((on, i) => {
      const at = this.gone[i] ?? 0;
      return on ? Math.max(at - step, 0) : Math.min(at + step, 1);
    });
    if (gone.length !== this.gone.length || gone.some((at, i) => at !== this.gone[i])) {
      this.gone = gone;
      this.shown = gone.map((at) => 1 - at * at * (3 - 2 * at));
    }
    return this.shown;
  }
}

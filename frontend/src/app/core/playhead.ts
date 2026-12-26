import type { Playheads } from './models/backend';

/** The playheads are drawn where they were this long before the last instant told (ms), more
 * than one instant is told after another: they are then drawn between two known instants, never
 * ahead of a stop, a start or a scratch not told yet. */
const MARGIN_MS = 8;
/** Instants further apart than this (ms) are not of a deck moving all along. */
const FURTHEST_MS = 60;
/** How long a playhead moves on by itself once nothing more is told (ms). */
const ALONE_MS = 100;
/** How much later the instants may come each time (ms): the clocks of the page and of the backend
 * are matched on the instants that came the soonest, forgotten at this pace. */
const LATER_MS = 0.01;
/** The clocks matched anew past this gap (ms): the computer slept. */
const LOST_MS = 1000;
/** Moved further than this between two instants (s), more than the fastest scratch does, a
 * playhead jumped: it is not drawn going there. */
const JUMP_S = 0.2;
/** The instants kept: enough to draw between two of them. */
const KEPT = 16;

/** What of `behind` is taken each time the instants come further apart, and closer. */
const WIDENS = 0.2;
const NARROWS = 0.01;

/**
 * Where the playheads are, frame after frame, from the instants the backend tells. They are drawn
 * a little late, on the path they did take, and as evenly as the audio plays: neither how late an
 * instant came nor how busy the page was shows.
 */
export class PlayheadPath {
  private readonly told: Playheads[] = [];
  /** What the page's clock reads at an instant of the backend's, less that instant. */
  private ahead: number | null = null;
  /** How far apart the instants are told (ms). */
  private apart = MARGIN_MS;

  /** `playheads`, told at `now` (performance.now()). */
  tell(playheads: Playheads, now = performance.now()) {
    const before = this.told.at(-1);
    if (before && playheads.atMs <= before.atMs) this.told.length = 0;
    const ahead = now - playheads.atMs;
    const known = this.ahead !== null && Math.abs(ahead - this.ahead) < LOST_MS;
    this.ahead = known ? Math.min(this.ahead! + LATER_MS, ahead) : ahead;
    const apart = before ? playheads.atMs - before.atMs : 0;
    if (apart > 0 && apart < FURTHEST_MS) {
      this.apart += (apart - this.apart) * (apart > this.apart ? WIDENS : NARROWS);
    }
    this.told.push(playheads);
    if (this.told.length > KEPT) this.told.shift();
  }

  /** Where the playhead of `deck` is drawn at `now` (s), none without a track. */
  at(deck: number, now = performance.now()): number | null {
    const last = this.told.length - 1;
    if (last < 0) return null;
    const drawnMs = now - this.ahead! - this.apart - MARGIN_MS;
    let i = last;
    while (i > 0 && this.told[i].atMs > drawnMs) i--;
    const from = this.told[i].decks[deck];
    if (!from) return this.told[last].decks[deck]?.[0] ?? null;
    const [positionS, speed] = from;
    const elapsedS = Math.min(Math.max(drawnMs - this.told[i].atMs, 0), ALONE_MS) / 1000;
    const to = i < last ? this.told[i + 1].decks[deck] : null;
    if (!to) return positionS + speed * elapsedS;
    const spanS = (this.told[i + 1].atMs - this.told[i].atMs) / 1000;
    const moved = to[0] - positionS;
    if (Math.abs(moved) > JUMP_S) return positionS + speed * elapsedS;
    return positionS + moved * (elapsedS / spanS);
  }
}

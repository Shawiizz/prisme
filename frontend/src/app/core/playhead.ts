import type { DeckStatus } from './models/backend';

/** A playhead as drawn: at `positionS` at `at` (performance.now()), moving at `speed`. */
export interface Playhead {
  at: number;
  positionS: number;
  speed: number;
  /** Stopped, how far past the position reported it is drawn (s): where it was seen stopping. */
  ahead?: number;
}

/** A status reports the position of its last audio block, a few milliseconds old by a
 * varying amount: drawn as reported, the waveform would shake, even step back. The drawn
 * playhead moves on at its speed and closes this share of its gap at each status... */
const PLAYHEAD_PULL = 0.1;
/** ...unless the gap is larger (s), or the speed changed by more: a jump, a scratch, a stop. */
const PLAYHEAD_JUMP_S = 0.015;
const PLAYHEAD_SPEED_CHANGE = 0.02;
/** A stop is told a status late, the playhead drawn on past it meanwhile: one this short of
 * where it was drawn (s) stays there, rather than be seen stepping back. */
const STOP_HOLD_S = 0.06;

/** The playhead to draw after `status`, from the one drawn before. */
export function followPlayhead(
  before: Playhead | null,
  status: DeckStatus,
  at = performance.now(),
): Playhead | null {
  if (!status.loaded) return null;
  const reported: Playhead = { at, positionS: status.positionS, speed: status.speed };
  if (!before) return reported;
  const predicted = before.positionS + before.speed * ((at - before.at) / 1000);
  if (status.speed === 0) return stopped(before, reported, predicted);
  const gap = status.positionS - predicted;
  // set off from where it was seen stopping, the gap closing as it plays
  const starting = before.speed === 0 && Math.abs(gap) < STOP_HOLD_S;
  const steady =
    starting ||
    (Math.abs(gap) < PLAYHEAD_JUMP_S &&
      Math.abs(status.speed - before.speed) < PLAYHEAD_SPEED_CHANGE);
  return steady ? { ...reported, positionS: predicted + gap * PLAYHEAD_PULL } : reported;
}

/** The playhead of a track `reported` stopped, drawn at `drawn` when told: kept where it was
 * seen stopping, and moved from there as the stopped track is moved, until it jumps. */
function stopped(before: Playhead, reported: Playhead, drawn: number): Playhead {
  const ahead = before.speed === 0 ? (before.ahead ?? 0) : drawn - reported.positionS;
  const moved = Math.abs(reported.positionS + ahead - drawn);
  const kept = ahead > 0 && ahead < STOP_HOLD_S && (before.speed !== 0 || moved < PLAYHEAD_JUMP_S);
  return kept ? { ...reported, positionS: reported.positionS + ahead, ahead } : reported;
}

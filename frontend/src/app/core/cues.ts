import type { Cue, CueSlot, Mark } from './models/backend';

/** The hot cue a cue is (from 0), else `null`. */
export function hotOf(cue: Cue): number | null {
  return typeof cue.slot === 'object' && 'hot' in cue.slot ? cue.slot.hot : null;
}

/** The mark of the intro or the outro a cue is, else `null`. */
export function markOf(cue: Cue): Mark | null {
  return typeof cue.slot === 'object' && 'mark' in cue.slot ? cue.slot.mark : null;
}

/** Whether two slots are the same. */
export function sameSlot(a: CueSlot, b: CueSlot): boolean {
  if (typeof a === 'string' || typeof b === 'string') return a === b;
  if ('hot' in a) return 'hot' in b && a.hot === b.hot;
  return 'mark' in b && a.mark === b.mark;
}

/** The marks that start a part, the intro or the outro. */
export function startsPart(mark: Mark): boolean {
  return mark === 'introStart' || mark === 'outroStart';
}

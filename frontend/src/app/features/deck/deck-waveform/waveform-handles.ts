import { markOf, startsPart } from '../../../core/cues';
import type { Cue, CueSlot, LoopEdge, LoopStatus } from '../../../core/models/backend';

/** A cue's flag at the top of the scrolling view, right of its line (CSS px). */
export const FLAG = { width: 14, height: 13 };
/** A mark's flag at the foot of the scrolling view: right of the line where its part starts,
 * left of it where it ends (CSS px). */
export const MARK_FLAG = { width: 38, height: 13 };
/** A tab of the loop's edge under the cues' flags, inside the loop (CSS px). */
export const LOOP_TAB = { width: 6, height: 14, top: FLAG.height + 2 };
/** Room around a handle a press still takes it in: a finger's (CSS px). */
const SLOP = 6;

/** What a press on the scrolling view takes and moves along it: a cue by its flag, an edge of
 * the loop by its tab. */
export type Handle = { cue: CueSlot } | { edge: LoopEdge };

/** The handle at `x`, `y` (CSS px) on a scrolling view showing `spanS` of the track from
 * `fromS` across `width` and `height`, if a press there takes one: the cues drawn last first,
 * then the loop's edges. */
export function handleAt(
  cues: readonly Cue[],
  loop: LoopStatus | null,
  x: number,
  y: number,
  view: { fromS: number; spanS: number; width: number; height: number },
): Handle | null {
  const xAt = (seconds: number) => ((seconds - view.fromS) / view.spanS) * view.width;
  const inside = (left: number, top: number, width: number, height: number) =>
    x >= left - SLOP && x <= left + width + SLOP && y >= top - SLOP && y <= top + height + SLOP;
  for (let i = cues.length - 1; i >= 0; i--) {
    const cue = cues[i];
    const line = xAt(cue.positionS);
    const mark = markOf(cue);
    // a mark's flag at the foot, inside its part; the others' at the top
    const taken =
      mark === null
        ? inside(line, 0, FLAG.width, FLAG.height)
        : inside(
            startsPart(mark) ? line : line - MARK_FLAG.width,
            view.height - MARK_FLAG.height,
            MARK_FLAG.width,
            MARK_FLAG.height,
          );
    if (taken) return { cue: cue.slot };
  }
  if (loop?.startS == null || loop.endS == null) return null;
  if (inside(xAt(loop.startS), LOOP_TAB.top, LOOP_TAB.width, LOOP_TAB.height))
    return { edge: 'in' };
  const end = xAt(loop.endS) - LOOP_TAB.width;
  if (inside(end, LOOP_TAB.top, LOOP_TAB.width, LOOP_TAB.height)) return { edge: 'out' };
  return null;
}

import type { BufferSize } from '../../core/models/backend';

/** How quick a card answers: the shorter the period the driver is asked for, the quicker, and
 * the likelier the sound is to break up. */
export type Reactivity = 'fast' | 'balanced' | 'stable';

export interface Step {
  kind: Reactivity;
  size: BufferSize;
}

/** The period each step aims at, in ms. */
const AIMS: Record<Reactivity, number> = { fast: 3, balanced: 6, stable: 12 };

/** The periods a card offers, told in three steps: the nearest to each aim; where the card's
 * periods are too few or too far from the aims to tell three apart, its shortest, its middle one
 * and its longest, or its shortest and its longest. */
export function reactivitySteps(sizes: readonly BufferSize[]): Step[] {
  if (sizes.length < 2) return [];
  const sorted = [...sizes].sort((a, b) => a.frames - b.frames);
  const last = sorted.length - 1;
  if (sorted.length >= 3) {
    const nearest = (ms: number) =>
      sorted.reduce((best, s) => (Math.abs(s.ms - ms) < Math.abs(best.ms - ms) ? s : best));
    const aimed = (Object.keys(AIMS) as Reactivity[]).map((kind) => nearest(AIMS[kind]));
    if (new Set(aimed.map((s) => s.frames)).size === 3) {
      return [
        { kind: 'fast', size: aimed[0] },
        { kind: 'balanced', size: aimed[1] },
        { kind: 'stable', size: aimed[2] },
      ];
    }
    return [
      { kind: 'fast', size: sorted[0] },
      { kind: 'balanced', size: sorted[Math.floor(last / 2)] },
      { kind: 'stable', size: sorted[last] },
    ];
  }
  return [
    { kind: 'fast', size: sorted[0] },
    { kind: 'stable', size: sorted[last] },
  ];
}

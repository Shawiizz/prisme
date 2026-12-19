import type { StemPart } from '../core/models/backend';

/** The parts of a separated track, in the order of the rows of what is told of each (its
 * activity, its waveform): the vocals and the instrumental, or the four stems. */
export function partsOfLanes(count: number): readonly StemPart[] {
  return count === 4 ? ['vocals', 'drums', 'bass', 'melody'] : ['vocals', 'instrumental'];
}

/** The token of each part's colour: the instrumental is what the other instruments are. */
export const STEM_TOKENS: Record<StemPart, string> = {
  vocals: '--pr-stem-vocals',
  drums: '--pr-stem-drums',
  bass: '--pr-stem-bass',
  melody: '--pr-stem-melody',
  instrumental: '--pr-stem-melody',
};

/** The colour of `part` as CSS reads it. */
export function stemColour(part: StemPart): string {
  return `var(${STEM_TOKENS[part]})`;
}

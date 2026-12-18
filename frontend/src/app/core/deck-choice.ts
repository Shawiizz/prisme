import type { TrackInfo } from './models/backend';

/** What a deck in use holds: its track, and whether the DJ hears or holds it. */
export interface DeckHold {
  deck: number;
  track: TrackInfo | null;
  plays: boolean;
}

/** Where a track of the library goes: on `deck`, or on the one the DJ chooses. */
export type DeckChoice = { deck: number } | { choose: true };

/**
 * Where a track double-clicked goes: on the first deck without a track; else on the only deck
 * whose track is stopped, wherever the others play; else the DJ chooses.
 */
export function deckToLoad(decks: readonly DeckHold[]): DeckChoice {
  const empty = decks.find((d) => !d.track);
  if (empty) return { deck: empty.deck };
  const stopped = decks.filter((d) => !d.plays);
  return stopped.length === 1 ? { deck: stopped[0].deck } : { choose: true };
}

/** The deck the DJ is most likely to want among `decks`: the first stopped, else the first. */
export function likelyDeck(decks: readonly DeckHold[]): number {
  return (decks.find((d) => !d.plays) ?? decks[0])?.deck ?? 0;
}

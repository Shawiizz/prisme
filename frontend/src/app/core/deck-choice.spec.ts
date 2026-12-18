import { deckToLoad, likelyDeck, type DeckHold } from './deck-choice';
import type { TrackInfo } from './models/backend';

const track = { title: 'Track' } as TrackInfo;

/** The decks from a word each: `-` empty, `s` stopped, `p` playing. */
const decks = (word: string): DeckHold[] =>
  [...word].map((state, deck) => ({
    deck,
    track: state === '-' ? null : track,
    plays: state === 'p',
  }));

describe('deckToLoad', () => {
  it.each([
    ['--', 0],
    ['s-', 1],
    ['p-', 1],
    ['ps-p', 2],
    ['pp-s', 2],
  ])('loads on the first deck without a track: %s -> deck %i', (word, deck) => {
    expect(deckToLoad(decks(word))).toEqual({ deck });
  });

  it.each([
    ['ps', 1],
    ['sp', 0],
    ['pspp', 1],
    ['ppps', 3],
  ])('loads on the only stopped deck, whichever others play: %s -> deck %i', (word, deck) => {
    expect(deckToLoad(decks(word))).toEqual({ deck });
  });

  it.each(['ss', 'pp', 'sspp', 'psss', 'pppp', 'ssss'])(
    'lets the DJ choose when none or several are stopped: %s',
    (word) => {
      expect(deckToLoad(decks(word))).toEqual({ choose: true });
    },
  );
});

describe('likelyDeck', () => {
  it('is the first stopped deck, else the first', () => {
    expect(likelyDeck(decks('pspp'))).toBe(1);
    expect(likelyDeck(decks('ss'))).toBe(0);
    expect(likelyDeck(decks('pp'))).toBe(0);
    expect(likelyDeck(decks('pppp'))).toBe(0);
  });
});

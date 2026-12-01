import { kept } from './same';

describe('kept', () => {
  const key = { camelot: '8A', shift: 0 };
  const before = {
    decks: [
      { key, position: 1 },
      { key, position: 2 },
    ],
    mode: 'int',
  };

  it('gives back what holds the same values as before', () => {
    const now = structuredClone(before);
    expect(kept(before, now)).toBe(before);
  });

  it('keeps of what changed the parts that did not', () => {
    const now = structuredClone(before);
    now.decks[1].position = 3;
    const shown = kept(before, now);
    expect(shown).toEqual(now);
    expect(shown.decks[0]).toBe(before.decks[0]);
    expect(shown.decks[1].key).toBe(key);
  });

  it('takes what is new as it came, when nothing of it was there before', () => {
    const now = { decks: [], mode: 'abs' };
    expect(kept(before, now)).toBe(now);
  });

  it('lets go of a field no longer told, and of items no longer there', () => {
    const now = { decks: [before.decks[0]] };
    const shown = kept(before, now);
    expect(shown).toEqual({ decks: [before.decks[0]] });
    expect('mode' in shown).toBe(false);
  });
});

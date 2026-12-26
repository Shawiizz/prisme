import { emptyText } from './list-labels';
import type { LibraryView } from '../../core/models/backend';

describe('emptyText', () => {
  const view = (changes: Partial<LibraryView>) =>
    ({ scope: 'list', source: { kind: 'crate', id: 1 }, ...changes }) as LibraryView;

  it('says what an empty list of its kind is, and what a search found', () => {
    expect(emptyText(view({}), '', null)).toBe('This crate is empty: drag tracks onto it');
    expect(emptyText(view({}), 'zz', null)).toBe('No track here matches');
    const prepare = view({ source: { kind: 'prepare' } });
    expect(emptyText(prepare, '', 'P')).toContain('press P');
    expect(emptyText(view({ scope: 'library' }), 'zz', null)).toBe('No analysed track matches');
  });
});

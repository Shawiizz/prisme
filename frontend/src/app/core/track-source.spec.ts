import { sameSource } from './track-source';

describe('sameSource', () => {
  it('tells a list by its kind, and by its folder or its id', () => {
    expect(sameSource({ kind: 'collection' }, { kind: 'collection' })).toBe(true);
    expect(sameSource({ kind: 'collection' }, { kind: 'prepare' })).toBe(false);
    expect(sameSource({ kind: 'folder', path: '/a' }, { kind: 'folder', path: '/a' })).toBe(true);
    expect(sameSource({ kind: 'folder', path: '/a' }, { kind: 'folder', path: '/b' })).toBe(false);
    expect(sameSource({ kind: 'crate', id: 1 }, { kind: 'crate', id: 1 })).toBe(true);
    expect(sameSource({ kind: 'crate', id: 1 }, { kind: 'history', id: 1 })).toBe(false);
    expect(sameSource({ kind: 'history', id: 1 }, { kind: 'history', id: 2 })).toBe(false);
  });
});

import type { TrackSource } from './models/backend';

/** Whether `a` and `b` name the same list. */
export function sameSource(a: TrackSource, b: TrackSource): boolean {
  switch (a.kind) {
    case 'folder':
      return b.kind === 'folder' && a.path === b.path;
    case 'crate':
    case 'history':
      return b.kind === a.kind && a.id === b.id;
    default:
      return a.kind === b.kind;
  }
}

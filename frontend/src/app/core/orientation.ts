import { DestroyRef, Signal, inject, signal } from '@angular/core';

/** Whether the screen is wider than tall: a phone or a tablet held sideways, a window lying
 * down. To be called where `inject` works. */
export function landscape(): Signal<boolean> {
  return mediaMatches('(orientation: landscape)');
}

/** Whether the screen matches the media `query`, as it turns or changes size. To be called where
 * `inject` works. */
export function mediaMatches(query: string): Signal<boolean> {
  const list = matchMedia(query);
  const matches = signal(list.matches);
  const follow = () => matches.set(list.matches);
  list.addEventListener('change', follow);
  inject(DestroyRef).onDestroy(() => list.removeEventListener('change', follow));
  return matches.asReadonly();
}

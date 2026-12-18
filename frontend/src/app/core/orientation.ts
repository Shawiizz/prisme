import { DestroyRef, Signal, inject, signal } from '@angular/core';

/** Whether the screen is wider than tall: a phone or a tablet held sideways, a window lying
 * down. To be called where `inject` works. */
export function landscape(): Signal<boolean> {
  return matching('(orientation: landscape)');
}

/** Whether the screen matches the media `query`, as it turns or changes size. */
function matching(query: string): Signal<boolean> {
  const list = matchMedia(query);
  const matches = signal(list.matches);
  const follow = () => matches.set(list.matches);
  list.addEventListener('change', follow);
  inject(DestroyRef).onDestroy(() => list.removeEventListener('change', follow));
  return matches.asReadonly();
}

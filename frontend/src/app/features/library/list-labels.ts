import { computed } from '@angular/core';
import { Text, locale, t } from '../../core/i18n/i18n';
import type { LibraryView, TrackSource } from '../../core/models/backend';

/** What an empty list says; the prepare list's names the key that adds to it, if it has one. */
const EMPTY_LIST: Record<TrackSource['kind'], (key: string | null) => string> = {
  folder: () => t('No audio file in this folder'),
  crate: () => t('This crate is empty: drag tracks onto it'),
  history: () => t('No track in this set'),
  prepare: (key) =>
    key
      ? t('Drag tracks here or press {key} to line them up for the set', { key })
      : t('Drag tracks here to line them up for the set'),
  collection: () => t('Your library is empty: add a music folder in the settings'),
  elsewhere: () => t('Every track is in your folders'),
};

/** What the list `view` says when it shows no track: that the search for `filter` found none, or,
 * without one, what its kind of list says (`prepareKey`, the key adding to the prepare list). */
export function emptyText(view: LibraryView | null, filter: string, prepareKey: string | null) {
  const searched = filter.trim() !== '';
  if ((view?.scope ?? 'list') === 'list') {
    return searched
      ? t('No track here matches')
      : EMPTY_LIST[view?.source.kind ?? 'folder'](prepareKey);
  }
  return searched ? t('No analysed track matches') : t('Type to search every analysed track');
}

/** What each kind of list is called. */
export const LIST_LABEL: Record<TrackSource['kind'], Text> = {
  folder: () => t('Folder'),
  crate: () => t('Crate'),
  history: () => t('Set'),
  prepare: () => t('Prepare'),
  collection: () => t('Collection'),
  elsewhere: () => t('Elsewhere'),
};
/** Whole sentences: the words around the list's name change with it in other languages. */
export const SEARCH_PLACEHOLDER: Record<TrackSource['kind'], Text> = {
  folder: () => t('Search in this folder'),
  crate: () => t('Search in this crate'),
  history: () => t('Search in this set'),
  prepare: () => t('Search in the prepare list'),
  collection: () => t('Search in the collection'),
  elsewhere: () => t('Search in the tracks from elsewhere'),
};

const SESSION_DATE = computed(
  () =>
    new Intl.DateTimeFormat(locale(), {
      weekday: 'short',
      day: 'numeric',
      month: 'short',
      hour: '2-digit',
      minute: '2-digit',
    }),
);

/** A set of the history by when it started: `Sat 10 Oct, 21:30`. */
export function sessionLabel(startedAtMs: number): string {
  return SESSION_DATE().format(startedAtMs);
}

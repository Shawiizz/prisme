import { Injectable, computed, inject, signal } from '@angular/core';
import { EngineService } from './engine.service';
import { MainView } from '../models/backend';

/** The pages of the settings. */
export type SettingsCategory =
  'connections' | 'dj' | 'library' | 'controllers' | 'shortcuts' | 'interface' | 'about';

/** Where the settings are open: a page, and the setting to point out on it. */
export interface SettingsPlace {
  category: SettingsCategory;
  setting: string | null;
}

/** What an action asks of the library in sight: brought up, its tracks gone through (which
 * any list of them shows), left once a track is loaded from it, or brought up and left in turn
 * (the key showing it). */
export type LibrarySight = 'show' | 'browse' | 'past' | 'done' | 'toggle';

/** What the backend tells done of a turn of the library's knob back from its first track or
 * list: past the top, a phone lets its library go. */
const PAST_FIRST = 'library.browse.past';

/** The actions going through the tracks of the list shown: its cursor, its order, the
 * selection, the preview, another list opened. */
const BROWSING =
  /^library\.(browse|previous|next|page\.(previous|next)|sort\.\w+|preview(\.seek)?|selectAll|clearSelection|list\.open)$/;

/**
 * What the action `id` done (by a controller, a key, the command palette) asks of the library
 * in sight: its browsing goes through its tracks; its search, its lists and the rest bring it
 * up; a load leaves it, the track chosen; the key showing it shows or leaves it. A double, the
 * preview stopped and the actions of the decks, the mixer or the effects leave the screen as it
 * is (`null`): the hands are on the controller, the DJ may be choosing a track.
 */
export function librarySight(id: string): LibrarySight | null {
  if (id === 'general.library') return 'toggle';
  if (id === PAST_FIRST) return 'past';
  if (!id.startsWith('library.')) return null;
  if (/^library\.load\d*(\.play)?$/.test(id)) return 'done';
  if (/^library\.double\d$/.test(id) || id === 'library.preview.stop') return null;
  return BROWSING.test(id) ? 'browse' : 'show';
}

/** What is open over the main screen: the connections, the settings, the command palette. */
@Injectable({ providedIn: 'root' })
export class NavigationService {
  private readonly engine = inject(EngineService);
  /** What the main window shows: the decks with the library below, or the library enlarged
   * with the decks on one line each (`general.library`). */
  readonly view = computed(() => this.engine.told().mainView ?? 'whole');
  readonly settings = signal<SettingsPlace | null>(null);
  /** The connections screen is open over the window. */
  readonly connections = signal(false);
  readonly palette = signal(false);
  /** The pop-up that adds tracks to the list shown. */
  readonly quickAdd = signal(false);
  /** The dialogs that bring in another program's collection and take lists out. */
  readonly importing = signal(false);
  readonly exporting = signal(false);
  /** The track to load, while the DJ chooses the deck it goes on. */
  readonly deckChoice = signal<{ path: string; playedAtMs: number | null } | null>(null);
  /** What was asked of the library in sight last, each time anew: a phone shows its screen,
   * or the one it was brought over. */
  readonly libraryWanted = signal<{ sight: LibrarySight } | null>(null);
  /** The action a controller or a key did last, each time anew: a phone shows the setting it
   * moves where its screen does not. */
  readonly moved = signal<{ id: string } | null>(null);
  /** The main screen is covered: its keyboard shortcuts wait. */
  readonly covered = computed(
    () =>
      this.settings() !== null ||
      this.connections() ||
      this.palette() ||
      this.quickAdd() ||
      this.deckChoice() !== null,
  );

  /** Shows `view` in the main window. */
  showView(view: MainView) {
    if (view !== this.view()) void this.engine.perform('general.library', 1);
  }

  /** A page of the settings, or the connections, which are a screen of their own. */
  openSettings(category: SettingsCategory = 'dj', setting: string | null = null) {
    if (category === 'connections') {
      this.openConnections();
      return;
    }
    this.palette.set(false);
    this.settings.set({ category, setting });
  }

  openConnections() {
    this.palette.set(false);
    this.settings.set(null);
    this.connections.set(true);
  }

  closeConnections() {
    this.connections.set(false);
  }

  toggleConnections() {
    if (this.connections()) this.closeConnections();
    else this.openConnections();
  }

  closeSettings() {
    this.settings.set(null);
  }

  /** The page is open: close it; otherwise open it. */
  toggleSettings(category: SettingsCategory) {
    if (this.settings()?.category === category) this.closeSettings();
    else this.openSettings(category);
  }

  togglePalette() {
    this.palette.update((open) => !open);
  }

  /** Opens the pop-up that adds tracks to the list shown, the library in sight. */
  openQuickAdd() {
    this.palette.set(false);
    this.showLibrary();
    this.quickAdd.set(true);
  }

  /** The library is wanted in sight (a crate opened from the palette, its search). */
  showLibrary() {
    this.libraryWanted.set({ sight: 'show' });
  }

  /** A track was loaded from the library: a library brought up to choose it is left. */
  loaded() {
    this.libraryWanted.set({ sight: 'done' });
  }

  /** The action `id` was done (the backend tells those of the library, whoever asked, and the
   * settings a controller moves): the library brought into sight or left as it asks
   * (`librarySight`), else the setting it moves shown. */
  done(id: string) {
    const sight = librarySight(id);
    if (sight) this.libraryWanted.set({ sight });
    else this.moved.set({ id });
  }
}

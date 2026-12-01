import { Component, computed, effect, inject, signal, untracked, viewChild } from '@angular/core';
import { ControllerService } from '../../core/control/controller.service';
import { closedByBack } from '../../core/back';
import { BACKEND_NAMES } from '../../core/models/audio';
import { ANDROID } from '../../core/platform';
import { EngineService } from '../../core/services/engine.service';
import { PreferencesService } from '../../core/services/preferences.service';
import { LibraryService } from '../../core/services/library.service';
import { LibrarySight, NavigationService } from '../../core/services/navigation.service';
import { RecordingService } from '../../core/services/recording.service';
import { SettingsService } from '../../core/services/settings.service';
import { Text, t } from '../../core/i18n/i18n';
import { TPipe } from '../../core/i18n/t.pipe';
import { errorText } from '../../core/errors';
import { Dismiss, overlay } from '../../shared/overlay';
import { Sheet } from '../../shared/sheet';
import { formatClock } from '../../shared/time';
import { CommandPalette } from '../command-palette/command-palette';
import { PhoneDecks } from './phone-decks';
import { PhoneLibrary } from './phone-library';
import { PhoneMoved } from './phone-moved';
import { PhoneRecord } from './phone-record';
import { PhoneSettings } from './phone-settings';
import { PhoneSight } from './phone-sight';

type Tab = 'decks' | 'library' | 'settings';
type Screen = Exclude<Tab, 'library'>;

/**
 * Prisme on a phone: the decks and the settings, a screen each, and the library risen over
 * them and gone again. The decks follow what is plugged in: a controller, or records through
 * a sound card, and they only show what is read from afar; nothing, and their controls come
 * under the thumbs (the key at the top says otherwise, kept from one start to the next).
 */
@Component({
  selector: 'app-phone',
  templateUrl: './phone.html',
  styleUrl: './phone.scss',
  host: { '[class.android]': 'ANDROID' },
  providers: [PhoneSight],
  imports: [
    CommandPalette,
    Dismiss,
    PhoneDecks,
    PhoneLibrary,
    PhoneMoved,
    PhoneRecord,
    PhoneSettings,
    Sheet,
    TPipe,
  ],
})
export class Phone {
  protected readonly ANDROID = ANDROID;
  protected readonly engine = inject(EngineService);
  protected readonly tracks = inject(LibraryService);
  protected readonly navigation = inject(NavigationService);
  protected readonly recording = inject(RecordingService);
  private readonly settings = inject(SettingsService);
  private readonly controllers = inject(ControllerService);
  private readonly inSight = inject(PhoneSight);

  protected readonly screen = signal<Screen>('decks');
  /** The library is risen over the screen. */
  protected readonly library = signal(false);
  private readonly librarySheet = viewChild(Sheet);
  private readonly settingsScreen = viewChild(PhoneSettings);
  /** The choice of what to record is open. */
  protected readonly recordMenu = signal(false);
  protected readonly tabs: { id: Tab; label: Text }[] = [
    {
      id: 'decks',
      label: () => t('Decks'),
    },
    {
      id: 'library',
      label: () => t('Library'),
    },
    {
      id: 'settings',
      label: () => t('Settings'),
    },
  ];

  /** The sound card and how long it waits: `AAudio · DDJ-FLX2 · 5.3 ms`. */
  protected readonly audio = computed(() => {
    const info = this.settings.info();
    if (!this.engine.audioRunning() || !info) return null;
    const period = this.settings.period();
    return [BACKEND_NAMES[info.backend], info.device, ...(period ? [period] : [])].join(' · ');
  });
  /** The sound card chosen is missing, the default device playing meanwhile: its name, '' for
   * the first one its driver finds. */
  protected readonly missing = computed(() => this.settings.info()?.missing ?? null);
  /** The USB card the DJ is asked to let Prisme open, or refused it, in words. */
  protected readonly asked = this.settings.asked;

  /** The hands are elsewhere: on a controller open, or on the records that drive a deck. */
  private readonly preferences = inject(PreferencesService);
  private readonly hardware = computed(
    () =>
      this.controllers.canLearn() ||
      this.engine.deckIndexes().some((d) => this.engine.decks()[d].vinylEnabled),
  );
  /** What the DJ chose instead, with the key at the top. */
  protected readonly touch = computed(() => this.preferences.ui().phoneTouch ?? !this.hardware());

  protected readonly clock = formatClock;

  constructor() {
    // a page of the settings asked for from elsewhere is shown on their screen
    effect(() => {
      if (this.navigation.settings()) untracked(() => this.show('settings'));
    });
    // the library brought into sight by what is done in it, a controller's knob say
    effect(() => {
      const wanted = this.navigation.libraryWanted();
      if (wanted) untracked(() => this.sight(wanted.sight));
    });
    closedByBack(
      () => this.navigation.palette(),
      () => this.navigation.palette.set(false),
    );
    overlay(this.library, () => this.leaveLibrary());
  }

  /** Whether the key of `tab` is lit: the library's while it is risen, else the screen's. */
  protected isShown(tab: Tab): boolean {
    return this.library() ? tab === 'library' : tab === this.screen();
  }

  /** The library rises over the screen, or goes, touched again; another screen is shown, the
   * library gone, and the settings touched again while shown go back to their list. */
  protected select(tab: Tab) {
    if (tab === 'library') {
      if (this.library()) this.leaveLibrary();
      else this.library.set(true);
      return;
    }
    if (tab === 'settings' && this.screen() === 'settings' && !this.library()) {
      this.settingsScreen()?.home();
    } else {
      this.show(tab);
    }
  }

  private show(screen: Screen) {
    this.library.set(false);
    this.screen.set(screen);
  }

  /** The library slides down out of sight. */
  protected leaveLibrary() {
    const sheet = this.librarySheet();
    if (sheet) sheet.close();
    else this.library.set(false);
  }

  /** Brings the library up over the screen shown, the palette closed, or lets it go, as `sight`
   * asks: a track loaded, or the knob turned on past the top, leaves it. Its tracks gone through
   * stay where the screen shows them (under the decks), but for its lists. */
  private sight(sight: LibrarySight) {
    if (sight === 'done' || sight === 'past' || (sight === 'toggle' && this.library())) {
      this.leaveLibrary();
      return;
    }
    this.navigation.palette.set(false);
    const tracksShown =
      !this.library() && this.inSight.tracks() && this.tracks.view()?.focus !== 'lists';
    if (sight !== 'browse' || !tracksShown) this.library.set(true);
  }

  protected toggleTouch() {
    this.preferences
      .set('phoneTouch', !this.touch())
      .catch((e) => this.engine.error.set(errorText(e)));
  }
}

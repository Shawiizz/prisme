import { Component, computed, effect, inject, signal, untracked, viewChild } from '@angular/core';
import { closedByBack } from '../../core/back';
import { BACKEND_NAMES } from '../../core/models/audio';
import { ANDROID } from '../../core/platform';
import { EngineService } from '../../core/services/engine.service';
import { LayerService } from '../../core/services/layer.service';
import { LibraryService } from '../../core/services/library.service';
import { LibrarySight, NavigationService } from '../../core/services/navigation.service';
import { RecordingService } from '../../core/services/recording.service';
import { RigService } from '../../core/services/rig.service';
import { SettingsService } from '../../core/services/settings.service';
import { t } from '../../core/i18n/i18n';
import { TPipe } from '../../core/i18n/t.pipe';
import { Dismiss, overlay } from '../../shared/overlay';
import { Sheet } from '../../shared/sheet';
import { deckLetter, formatClock } from '../../shared/time';
import { CommandPalette } from '../command-palette/command-palette';
import { PhoneBrowse } from './phone-browse';
import { PhoneDecks } from './phone-decks';
import { PhoneLibrary } from './phone-library';
import { PhoneMenu, PhoneMenuEntry } from './phone-menu';
import { PhoneRecord } from './phone-record';
import { PhoneSettings } from './phone-settings';

/**
 * Prisme on a phone, propped beside a controller: the decks read from a step away, a thin strip
 * above them (the sound card, the record key, the menu) and nothing else on screen while it
 * plays. The library and the settings are touched before the set, from the menu, and rise over
 * the decks; the tracks the controller's knob goes through come up by themselves.
 */
@Component({
  selector: 'app-phone',
  templateUrl: './phone.html',
  styleUrl: './phone.scss',
  host: { '[class.android]': 'ANDROID' },
  providers: [PhoneBrowse],
  imports: [
    CommandPalette,
    Dismiss,
    PhoneDecks,
    PhoneLibrary,
    PhoneMenu,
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
  protected readonly layer = inject(LayerService);
  private readonly settings = inject(SettingsService);
  private readonly rig = inject(RigService);
  private readonly browse = inject(PhoneBrowse);

  /** The menu is open. */
  protected readonly menu = signal(false);
  /** The library is risen over the decks. */
  protected readonly library = signal(false);
  /** The settings are risen over the decks. */
  protected readonly settingsOpen = signal(false);
  private readonly librarySheet = viewChild('libraryRef', { read: Sheet });
  private readonly settingsSheet = viewChild('settingsRef', { read: Sheet });
  /** The choice of what to record is open. */
  protected readonly recordMenu = signal(false);

  protected pressRecord() {
    if (!this.recording.startCabled()) this.recordMenu.set(true);
  }

  /** The sound card and how long it waits: `AAudio · DDJ-FLX2 · 5.3 ms`. */
  protected readonly audio = computed(() => {
    const info = this.settings.info();
    if (!this.engine.audioRunning() || !info) return null;
    const period = this.settings.period();
    return [BACKEND_NAMES[info.backend], info.device, ...(period ? [period] : [])].join(' · ');
  });
  /** The sound card the audience should hear is away, or does not open: its name, '' where it has
   * none. */
  protected readonly missing = computed(() => this.settings.info()?.missing ?? null);
  /** The audio runs and nothing Prisme plays goes to an output. */
  protected readonly silent = computed(
    () => this.engine.audioRunning() && !this.asked() && !this.rig.schematic().heard,
  );
  /** The USB card the DJ is asked to let Prisme open, or refused it, in words. */
  protected readonly asked = this.settings.asked;
  /** The layers of decks to choose from, with four decks: `A B`, `C D`. */
  protected readonly layers = computed(() =>
    Array.from({ length: this.layer.count() }, (_, index) => {
      const decks = this.engine.deckIndexes().slice(index * 2, index * 2 + 2);
      const names = decks.map(deckLetter);
      return {
        index,
        name: names.join(' '),
        label: t('Decks {decks}', { decks: names.join(', ') }),
      };
    }),
  );

  protected readonly clock = formatClock;

  constructor() {
    // a page of the settings asked for from elsewhere is shown over the decks
    effect(() => {
      if (this.navigation.settings()) untracked(() => this.settingsOpen.set(true));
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
    closedByBack(this.browse.open, () => this.browse.hide());
    overlay(this.library, () => this.leaveLibrary());
    overlay(this.settingsOpen, () => this.leaveSettings());
  }

  protected choose(entry: PhoneMenuEntry) {
    if (entry === 'library') this.library.set(true);
    else if (entry === 'settings') this.settingsOpen.set(true);
    else this.navigation.palette.set(true);
  }

  /** The library slides down out of sight. */
  protected leaveLibrary() {
    const sheet = this.librarySheet();
    if (sheet) sheet.close();
    else this.library.set(false);
  }

  /** The settings slide down out of sight, a page of them closed. */
  protected leaveSettings() {
    const sheet = this.settingsSheet();
    if (sheet) sheet.close();
    else this.closeSettings();
  }

  protected closeSettings() {
    this.navigation.closeSettings();
    this.settingsOpen.set(false);
  }

  /** Brings the list of tracks up over the waves, or the library over the decks, or lets them
   * go, as `sight` asks: the knob going through the tracks raises the list; a track loaded, or
   * the knob turned on past the top, leaves it; its lists and its search are in the library. */
  private sight(sight: LibrarySight) {
    if (sight === 'done' || sight === 'past') {
      this.browse.hide();
      this.leaveLibrary();
    } else if (sight === 'toggle') {
      if (this.library()) this.leaveLibrary();
      else this.browse.toggle();
    } else {
      this.navigation.palette.set(false);
      const lists = this.tracks.view()?.focus === 'lists';
      if (sight !== 'browse' || lists) this.library.set(true);
      else if (!this.library()) this.browse.show();
    }
  }
}

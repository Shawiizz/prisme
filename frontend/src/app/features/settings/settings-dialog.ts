import {
  Component,
  ElementRef,
  OnInit,
  afterRenderEffect,
  computed,
  inject,
  signal,
  viewChild,
} from '@angular/core';
import { invoke } from '@tauri-apps/api/core';
import { getVersion } from '@tauri-apps/api/app';
import { SettingsService } from '../../core/services/settings.service';
import { EngineService } from '../../core/services/engine.service';
import { PreferencesService } from '../../core/services/preferences.service';
import { UpdateService } from '../../core/services/update.service';
import { ScreensService } from '../../core/services/screens.service';
import { StemsService } from '../../core/services/stems.service';
import { NavigationService, SettingsCategory } from '../../core/services/navigation.service';
import type { Settings } from '../../core/services/preferences.service';
import { LANGUAGES, language, t } from '../../core/i18n/i18n';
import { TPipe } from '../../core/i18n/t.pipe';
import { ControllersSettings } from '../controllers/controllers-settings';
import { ShortcutsSettings } from '../shortcuts/shortcuts-settings';
import { ANDROID, PHONE } from '../../core/platform';
import { SETTINGS_PAGES } from './settings-catalog';
import { SettingsSearch } from './settings-search';
import { SettingControl, SettingRow } from './setting-row';
import { ScreensMap } from './screens-map';
import { SettingsIcon } from './settings-icon';
import { megabytes, percent, rangeName } from '../../shared/readout';
import { errorText } from '../../core/errors';
import { Dismiss, overlay } from '../../shared/overlay';
import { WaveColoursPicker, WaveStylePicker } from './wave-look/wave-look';
import type {
  DecksContent,
  GridLines,
  JogNudge,
  ModelId,
  QuantizeStep,
  Theme,
} from '../../core/models/backend';
import { CloseMark } from '../../shared/close-mark';
import { SearchClear } from '../../shared/search-clear';

/**
 * The settings: a sidebar of pages with a search over every setting, the page or the
 * results as rows grouped in cards. Every setting applies at once. Where the sound goes is a
 * screen of its own, the connections, which the first page of the sidebar opens. On a phone, a
 * page of its settings screen (`app-phone-settings`).
 */
@Component({
  selector: 'app-settings-dialog',
  templateUrl: './settings-dialog.html',
  styleUrls: ['./settings-dialog.scss', './settings-dialog.phone.scss'],
  imports: [
    CloseMark,
    SearchClear,
    TPipe,
    ControllersSettings,
    SettingsIcon,
    ShortcutsSettings,
    Dismiss,
    SettingRow,
    SettingControl,
    ScreensMap,
    WaveColoursPicker,
    WaveStylePicker,
  ],
  providers: [SettingsSearch],
})
export class SettingsDialog implements OnInit {
  protected readonly service = inject(SettingsService);
  protected readonly engine = inject(EngineService);
  protected readonly preferences = inject(PreferencesService);
  protected readonly updates = inject(UpdateService);
  protected readonly stems = inject(StemsService);
  private readonly navigation = inject(NavigationService);
  protected readonly search = inject(SettingsSearch);
  protected readonly screens = inject(ScreensService);

  protected readonly pages = SETTINGS_PAGES;
  /** On a phone the head's button goes back to the pages, and there is no screen below. */
  protected readonly PHONE = PHONE;
  protected readonly ANDROID = ANDROID;
  protected readonly languages = LANGUAGES;
  protected readonly themes: { id: Theme; label: () => string }[] = [
    { id: 'dark', label: () => t('Dark') },
    { id: 'light', label: () => t('Light') },
    { id: 'contrast', label: () => t('Contrast') },
    { id: 'system', label: () => t('System') },
  ];
  protected readonly gridLines: { id: GridLines; label: () => string }[] = [
    { id: 'thin', label: () => t('Thin') },
    { id: 'medium', label: () => t('Medium') },
    { id: 'thick', label: () => t('Thick') },
  ];
  protected readonly decksContents: { id: DecksContent; label: () => string }[] = [
    { id: 'wavesAndDecks', label: () => t('Waves and decks') },
    { id: 'waves', label: () => t('Waves only') },
  ];
  protected readonly decks = this.engine.deckIndexes;
  protected readonly rangeName = rangeName;
  /** What the settings offer where there are a few values. */
  protected readonly choices = this.preferences.choices;

  protected readonly category = computed(() => this.navigation.settings()?.category ?? 'dj');
  protected readonly page = computed(
    () => this.pages.find((p) => p.id === this.category()) ?? this.pages[0],
  );

  private readonly body = viewChild.required<ElementRef<HTMLElement>>('body');

  protected readonly language = language;
  protected readonly dj = this.preferences.dj;
  /** What the backend keeps of the DJ's preferences as the actions change them. */
  protected readonly quantize = computed(() => this.engine.told().quantize);
  protected readonly quantizeSteps: { value: QuantizeStep; label: string }[] = [
    { value: 'beat', label: '1' },
    { value: 'half', label: '1/2' },
    { value: 'quarter', label: '1/4' },
    { value: 'eighth', label: '1/8' },
  ];
  protected readonly jogNudges: { value: JogNudge; label: () => string }[] = [
    { value: 'soft', label: () => t('Soft') },
    { value: 'normal', label: () => t('Normal') },
    { value: 'strong', label: () => t('Strong') },
  ];
  protected readonly pitchRange = computed(() => this.engine.told().pitchRange);
  protected readonly pauseWhilePlaying = computed(
    () => this.preferences.library().pauseWhilePlaying,
  );
  protected readonly separateOnLoad = computed(() => this.stems.state().onLoad);
  /** The setting each separation model is listed under. */
  protected readonly MODEL_SETTINGS: Record<ModelId, string> = {
    vocals: 'library.stemsModel',
    'drums-bass': 'library.stemsDrumsBass',
    'four-fast': 'library.stemsFour',
  };
  protected readonly error = signal<string | null>(null);
  protected readonly diagnosticsSaved = signal(false);
  protected readonly version = signal('');

  constructor() {
    // what opens it answers the back gesture
    overlay(
      () => true,
      () => this.close(),
      { back: false },
    );
    afterRenderEffect(() => {
      const setting = this.navigation.settings()?.setting;
      if (!setting) return;
      const row = this.body().nativeElement.querySelector(`[data-setting="${setting}"]`);
      row?.scrollIntoView({ block: 'center' });
      this.search.pointed.set(setting);
    });
  }

  async ngOnInit() {
    if (!PHONE) this.saved(this.screens.look());
    this.version.set(await getVersion().catch(() => ''));
  }

  /** Shows a page (and leaves the search); the connections, a screen of their own, take the
   * place of the settings. */
  go(category: SettingsCategory) {
    if (category === 'connections') {
      this.navigation.openConnections();
      return;
    }
    this.search.query.set('');
    this.navigation.openSettings(category);
    this.body().nativeElement.scrollTop = 0;
  }

  /** Escape empties the search first, then closes. */
  clearSearch(event: Event) {
    if (!this.search.query()) return;
    event.stopPropagation();
    this.search.query.set('');
  }

  /** Whether a page shows: the current one, or any page with something found. */
  shows(category: SettingsCategory): boolean {
    const found = this.search.found();
    if (!found) return this.category() === category;
    return found.pages.has(category) || found.holding.has(category);
  }

  pageLabel(category: SettingsCategory): string {
    return this.pages.find((p) => p.id === category)?.label() ?? '';
  }

  close() {
    this.navigation.closeSettings();
  }

  set<K extends keyof Settings>(setting: K, value: Settings[K]) {
    this.saved(this.preferences.set(setting, value));
  }

  /** A preference saving, or a list read: what fails is told under the page. */
  private saved(saving: Promise<void>) {
    saving.catch((e) => this.error.set(errorText(e)));
  }

  /** Another number of decks is another engine: the audio starts again with it. */
  async setDeckCount(deckCount: number) {
    try {
      await this.preferences.set('deckCount', deckCount);
    } catch (e) {
      this.engine.error.set(errorText(e));
    }
  }

  protected readonly percent = percent;
  protected readonly megabytes = megabytes;

  protected readonly stemsFast = computed(() => this.preferences.library().stemsFast);

  async saveDiagnostics() {
    try {
      this.diagnosticsSaved.set(await this.service.saveDiagnostics());
    } catch (e) {
      this.error.set(errorText(e));
    }
  }

  /** Prisme's sources, in the system's browser. */
  protected openRepository() {
    invoke('open_repository').catch((e) => this.engine.error.set(errorText(e)));
  }
}

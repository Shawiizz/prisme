import { Component, computed, inject, signal } from '@angular/core';
import { getVersion } from '@tauri-apps/api/app';
import { closedByBack } from '../../core/back';
import { ControllerService } from '../../core/control/controller.service';
import { LANGUAGES, language, t } from '../../core/i18n/i18n';
import { TPipe } from '../../core/i18n/t.pipe';
import { BACKEND_NAMES } from '../../core/models/audio';
import { EngineService } from '../../core/services/engine.service';
import { LibraryService } from '../../core/services/library.service';
import { MixerService } from '../../core/services/mixer.service';
import { NavigationService, SettingsCategory } from '../../core/services/navigation.service';
import { PreferencesService } from '../../core/services/preferences.service';
import { SettingsService } from '../../core/services/settings.service';
import { UpdateService } from '../../core/services/update.service';
import { deckLetter } from '../../shared/time';
import { SETTINGS, SETTINGS_PAGES, matches, normalize } from '../settings/settings-catalog';
import { SettingsDialog } from '../settings/settings-dialog';
import { SettingsIcon } from '../settings/settings-icon';
import type { QuantizeStep } from '../../core/models/backend';

/** The last part of a folder's path, its name. */
function folderName(path: string): string {
  return path.split(/[\\/]/).filter(Boolean).pop() ?? path;
}

/** The pages, in the groups the list shows them in: the set, what is set before it, Prisme. */
/** How finely quantize divides the beat, after its name: nothing for the whole beat. */
const STEP_NAMES: Record<QuantizeStep, string> = {
  beat: '',
  half: ' 1/2',
  quarter: ' 1/4',
  eighth: ' 1/8',
};

const GROUPS: { label: (() => string) | null; pages: readonly SettingsCategory[] }[] = [
  { label: () => t('During the set'), pages: ['audio', 'turntables', 'mixing', 'dj'] },
  { label: () => t('Before the set'), pages: ['library', 'controllers', 'shortcuts'] },
  { label: null, pages: ['interface', 'about'] },
];

/**
 * The settings on a phone, as a phone lays its own out: a search over every setting, how the
 * sound goes, then the pages in groups, each with what it is set to; a page or a setting
 * touched takes the screen, and the back arrow or gesture, or Settings touched again, returns
 * to the list.
 */
@Component({
  selector: 'app-phone-settings',
  template: `
    @if (navigation.settings()) {
      <app-settings-dialog animate.enter="pr-push-in" />
    } @else {
      <h2>{{ 'Settings' | t }}</h2>
      <label class="search">
        <svg viewBox="0 0 16 16" aria-hidden="true">
          <circle cx="7" cy="7" r="5" />
          <path d="M11 11l4 4" />
        </svg>
        <input
          type="search"
          [placeholder]="'Search the settings' | t"
          [value]="query()"
          (input)="query.set($any($event.target).value)"
          [attr.aria-label]="'Search the settings' | t"
        />
      </label>
      @if (found(); as settings) {
        @if (settings.length) {
          <div class="pages">
            @for (s of settings; track s.id) {
              <button (click)="navigation.openSettings(s.page, s.id)">
                <app-settings-icon [page]="s.page" />
                <span class="name">{{ s.label() }}</span>
                <span class="value">{{ s.pageLabel }}</span>
                <svg viewBox="0 0 16 16" aria-hidden="true"><path d="M6 3l5 5-5 5" /></svg>
              </button>
            }
          </div>
        } @else {
          <p class="none">{{ 'Nothing matches “{q}”' | t: { q: query() } }}</p>
        }
      } @else {
        <div class="home" animate.enter="pr-back-in">
          <button class="sound" (click)="navigation.openSettings('audio')">
            <span>
              <span class="pr-label">{{ 'Sound' | t }}</span>
              <span class="reading"><i [class]="sound().state"></i>{{ sound().word }}</span>
            </span>
            <span>
              <span class="pr-label">{{ 'Latency' | t }}</span>
              <span class="reading pr-num">{{ settings.period() ?? '—' }}</span>
            </span>
            <span>
              <span class="pr-label">{{ 'Dropouts' | t }}</span>
              <span class="reading pr-num" [class.warn]="(dropouts() ?? 0) > 0">{{
                dropouts() ?? '—'
              }}</span>
            </span>
          </button>
          @for (group of groups; track $index) {
            @if (group.label; as label) {
              <h3 class="pr-label">{{ label() }}</h3>
            }
            <div class="pages">
              @for (page of group.pages; track page.id) {
                <button (click)="navigation.openSettings(page.id)">
                  <app-settings-icon [page]="page.id" />
                  <span class="name">{{ page.label() }}</span>
                  <span class="value">{{ values()[page.id] }}</span>
                  <svg viewBox="0 0 16 16" aria-hidden="true"><path d="M6 3l5 5-5 5" /></svg>
                </button>
              }
            </div>
          }
        </div>
      }
    }
  `,
  styleUrl: './phone-settings.scss',
  imports: [SettingsDialog, SettingsIcon, TPipe],
})
export class PhoneSettings {
  protected readonly navigation = inject(NavigationService);
  protected readonly settings = inject(SettingsService);
  private readonly engine = inject(EngineService);
  private readonly mixer = inject(MixerService);
  private readonly preferences = inject(PreferencesService);
  private readonly library = inject(LibraryService);
  private readonly controllers = inject(ControllerService);
  private readonly update = inject(UpdateService);
  private readonly pages = SETTINGS_PAGES;
  protected readonly groups = GROUPS.map((g) => ({
    label: g.label,
    pages: g.pages.flatMap((id) => this.pages.filter((p) => p.id === id)),
  }));
  protected readonly query = signal('');
  private readonly version = signal('');

  /** How the sound goes, at a glance. */
  protected readonly sound = computed(() => {
    const health = this.engine.status()?.health;
    if (health?.engineFailed) return { state: 'alert', word: t('Error') };
    if (!this.engine.audioRunning()) return { state: 'off', word: t('Stopped') };
    if (this.settings.info()?.missing != null) return { state: 'warn', word: t('Card missing') };
    return { state: 'on', word: t('Playing') };
  });
  protected readonly dropouts = computed(() =>
    this.engine.audioRunning() ? (this.engine.status()?.health?.overBudget ?? null) : null,
  );

  /** What each page is set to, in a few words. */
  protected readonly values = computed<Partial<Record<SettingsCategory, string>>>(() => {
    const info = this.settings.info();
    const decks = this.engine.decks();
    const driven = this.engine.deckIndexes().filter((d) => decks[d].vinylEnabled);
    const dj = this.preferences.dj();
    const plugged = this.controllers.controllers().filter((c) => c.plugged && c.enabled);
    const folders = this.library.folders();
    const main = folders.find((f) => f.main) ?? folders[0];
    const update = this.update.state();
    return {
      audio:
        this.engine.audioRunning() && info
          ? info.device || BACKEND_NAMES[info.backend]
          : t('Stopped'),
      turntables:
        driven.length > 1
          ? t('Decks {decks}', { decks: driven.map(deckLetter).join(', ') })
          : driven.length
            ? t('Deck {deck}', { deck: deckLetter(driven[0]) })
            : t('None'),
      mixing: this.mixer.internal() ? t('Prisme mixer') : t('Your mixer'),
      dj: `±${Math.round(dj.pitchRange * 100)} %${dj.quantize ? ` · Quantize${STEP_NAMES[dj.quantizeStep]}` : ''}`,
      library: main
        ? `${folderName(main.path)}${folders.length > 1 ? ` +${folders.length - 1}` : ''}`
        : t('No folder'),
      controllers:
        plugged.length === 1
          ? plugged[0].name
          : plugged.length
            ? t('{n} plugged in', { n: plugged.length })
            : t('None plugged in'),
      interface: LANGUAGES.find((l) => l.id === language())?.name ?? '',
      about:
        update.stage === 'available' || update.stage === 'ready'
          ? t('{version} available', { version: update.version })
          : this.version(),
    };
  });

  /** The settings the search finds, by their name, what they do or their page; `null`
   * without a search. */
  protected readonly found = computed(() => {
    const words = normalize(this.query()).split(/\s+/).filter(Boolean);
    if (!words.length) return null;
    return SETTINGS.flatMap((s) => {
      const page = this.pages.find((p) => p.id === s.page);
      if (!page) return [];
      const text = `${s.label()} ${s.description()} ${page.label()} ${page.keywords}`;
      return matches(words, text) ? [{ ...s, pageLabel: page.label() }] : [];
    });
  });

  constructor() {
    closedByBack(
      () => this.navigation.settings() !== null,
      () => this.navigation.closeSettings(),
    );
    getVersion().then(
      (v) => this.version.set(v),
      () => undefined,
    );
  }

  /** Back to the list of the pages, from a page or a search. */
  home() {
    this.query.set('');
    this.navigation.closeSettings();
  }
}

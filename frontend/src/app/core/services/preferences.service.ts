import { Injectable, computed, effect, inject, signal, untracked } from '@angular/core';
import { invoke } from '@tauri-apps/api/core';
import { showLanguage } from '../i18n/i18n';
import { showTheme, showWaveformLook } from '../theme';
import { EngineService } from './engine.service';
import type { Key, Preferences, Setting, TakenKey } from '../models/backend';

/** Each setting the settings change, and its value. */
export type Settings = { [S in Setting as S['setting']]: S['value'] };

const told = signal<Preferences | null>(null);

/** The preferences as the backend told them (`loadPreferences`, or a test). */
export function tellPreferences(preferences: Preferences) {
  told.set(preferences);
}

/** The preferences as the backend keeps them, read before the interface starts, the language
 * and the theme shown in theirs. */
export async function loadPreferences(): Promise<void> {
  tellPreferences(await invoke<Preferences>('get_preferences'));
  showTheme(told()!.ui.theme);
  showWaveformLook(told()!.ui.waveform);
  await showLanguage(told()!.ui.language);
}

function choose<K extends keyof Settings>(setting: K, value: Settings[K]): Promise<void> {
  return invoke('set_preference', { setting: { setting, value } });
}

/** Preferences kept by the backend from one start to the next, as it tells them: each change
 * is one setting it puts in them. */
@Injectable({ providedIn: 'root' })
export class PreferencesService {
  private readonly engine = inject(EngineService);

  /** As the status stream tells them, else as read before the interface started
   * (`loadPreferences`): one or the other is there once the backend told what it mirrors. */
  private readonly current = computed(() => this.engine.controls()?.preferences ?? told()!);
  readonly dj = computed(() => this.current().dj);
  readonly library = computed(() => this.current().library);
  readonly ui = computed(() => this.current().ui);
  readonly updates = computed(() => this.current().updates);
  /** The keyboard's shortcuts in use. */
  readonly shortcuts = computed(() => this.current().shortcuts);
  /** The actions whose keys the DJ changed. */
  readonly changed = computed(() => this.current().changed);
  /** What the settings offer where there are a few values. */
  readonly choices = computed(() => this.current().choices);

  constructor() {
    effect(() => {
      const ui = (this.engine.controls()?.preferences ?? told())?.ui;
      const language = ui?.language;
      if (language !== undefined) untracked(() => void showLanguage(language));
      const theme = ui?.theme;
      if (theme !== undefined) untracked(() => showTheme(theme));
      const waveform = ui?.waveform;
      if (waveform !== undefined) untracked(() => showWaveformLook(waveform));
    });
  }

  /** `keys` given to `control` (`null`: Prisme's), taken from the actions that have them if
   * `take`: until then, those they would take are told back, nothing changed. */
  setKeys(control: string, keys: Key[] | null, take: boolean): Promise<TakenKey[]> {
    return invoke<TakenKey[]>('set_keys', { control, keys, take });
  }

  /** `setting` changed to `value`: shown once the backend tells it. */
  set<K extends keyof Settings>(setting: K, value: Settings[K]): Promise<void> {
    return choose(setting, value);
  }
}

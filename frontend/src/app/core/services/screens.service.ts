import { Injectable, computed, inject, signal } from '@angular/core';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import type { Screen } from '../models/backend';
import { PHONE } from '../platform';
import { NavigationService } from './navigation.service';
import { PreferencesService } from './preferences.service';

/**
 * The screens plugged in, and the decks in a window of their own on the one the DJ chose, full
 * screen there (`decks_window.rs`): a laptop's second screen, a touch screen beside it.
 */
@Injectable({ providedIn: 'root' })
export class ScreensService {
  private readonly preferences = inject(PreferencesService);
  private readonly navigation = inject(NavigationService);

  /** As last looked at. */
  readonly screens = signal<Screen[]>([]);
  /** The decks' window is open. */
  readonly open = signal(false);
  /** The screen the decks are on, if one is chosen. */
  readonly chosen = computed(() => this.preferences.ui().decksScreen);
  /** That screen is not plugged in. */
  readonly gone = computed(() => this.chosen() !== null && !this.plugged());

  private readonly plugged = computed(() => this.screens().some((s) => s.id === this.chosen()));

  /** Follows whether the decks' window is open: its screen unplugged, or the window closed. */
  async init(): Promise<void> {
    // a phone has one screen
    if (PHONE) return;
    await listen<boolean>('decks-open', ({ payload }) => this.open.set(payload));
    this.open.set(await invoke<boolean>('decks_open'));
  }

  /** The screens plugged in now. */
  async look(): Promise<void> {
    this.screens.set(await invoke<Screen[]>('list_screens'));
  }

  /** The decks on `screen` (its id), or in the main window alone (`null`). */
  async choose(screen: string | null): Promise<void> {
    await invoke('set_decks_screen', { screen });
    await this.look();
  }

  /** The decks' window open and in front; else, with no screen to put it on, where to choose
   * one. */
  async show(): Promise<void> {
    await this.look();
    if (this.plugged()) await invoke('set_decks_open', { open: true });
    else this.navigation.openSettings('interface', 'interface.decksScreen');
  }

  /** The decks' window closed if it is open, else shown. */
  async toggle(): Promise<void> {
    if (this.open()) await invoke('set_decks_open', { open: false });
    else await this.show();
  }
}

/** The screens numbered as read: from the top, then from the left (the system's own numbers
 * are not those its settings show). */
export function numbered(screens: readonly Screen[]): { screen: Screen; number: number }[] {
  const order = [...screens].sort((a, b) => a.y - b.y || a.x - b.x);
  return screens.map((screen) => ({ screen, number: order.indexOf(screen) + 1 }));
}

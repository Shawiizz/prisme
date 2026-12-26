import { NgTemplateOutlet } from '@angular/common';
import { Component, computed, inject, input } from '@angular/core';
import type { DecksContent } from '../../../core/models/backend';
import { TPipe } from '../../../core/i18n/t.pipe';
import { LayerService } from '../../../core/services/layer.service';
import { PreferencesService } from '../../../core/services/preferences.service';
import { ScreensService } from '../../../core/services/screens.service';
import { ViewService } from '../../../core/services/view.service';
import { deckLetter } from '../../../shared/time';
import { DeckDropTarget } from '../../deck/deck-drop/deck-drop-target';
import { DeckWaveform } from '../../deck/deck-waveform/deck-waveform';
import { SettingMoved } from '../../../shared/setting-moved/setting-moved';
import { ConsoleMixer } from '../console-mixer/console-mixer';
import { DeckHead } from '../deck-head/deck-head';
import { DeckPads } from '../deck-pads/deck-pads';
import { DeckPlay } from '../deck-play/deck-play';
import { DeckStems } from '../deck-stems/deck-stems';

/**
 * The decks as they are played, after rekordbox: the waves across the window (the zoom of the
 * two decks one against the other to line up their beats, each deck's whole track outside
 * them, A over and B under), then the console: a deck, the mixer, the same deck. With four
 * decks, the four zooms are stacked, whatever the two decks the console shows: the letter of
 * each brings its controls. A setting moved on a controller shows over the waves a moment.
 *
 * In the decks' window on a screen of their own (`apart`) it is all there is: the waves take
 * what the console leaves, or the whole screen when it shows the waves alone. The main window
 * then leaves its waves to that screen: the console has the room.
 */
@Component({
  selector: 'app-decks-screen',
  templateUrl: './decks-screen.html',
  styleUrl: './decks-screen.scss',
  host: { '[class.apart]': 'apart() !== null' },
  imports: [
    ConsoleMixer,
    DeckDropTarget,
    DeckHead,
    DeckPads,
    DeckPlay,
    DeckStems,
    DeckWaveform,
    NgTemplateOutlet,
    SettingMoved,
    TPipe,
  ],
})
export class DecksScreen {
  /** What the decks' own window shows; `null` in the main window. */
  readonly apart = input<DecksContent | null>(null);
  protected readonly layer = inject(LayerService);
  protected readonly view = inject(ViewService);
  private readonly screens = inject(ScreensService);
  private readonly preferences = inject(PreferencesService);
  protected readonly decks = this.layer.decks;
  protected readonly first = computed(() => this.decks()[0]);
  protected readonly second = computed(() => this.decks()[1]);
  /** The waves of more decks than the console shows. */
  protected readonly stacked = computed(() => this.layer.count() > 1);
  /** The decks whose whole track is over the zooms, and under them. */
  protected readonly above = computed(() =>
    this.layer.all().slice(0, Math.ceil(this.layer.all().length / 2)),
  );
  protected readonly below = computed(() => this.layer.all().slice(this.above().length));
  protected readonly letter = deckLetter;
  /** The waves are on a screen of their own, alone: not shown twice. */
  protected readonly wavesElsewhere = computed(
    () =>
      this.apart() === null &&
      this.screens.open() &&
      this.preferences.ui().decksContent === 'waves',
  );
}

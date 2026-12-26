import { NgTemplateOutlet } from '@angular/common';
import { Component, computed, inject, input } from '@angular/core';
import { mediaMatches } from '../../../core/orientation';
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

/** The least window that shows the controls of four decks and a library to choose from. */
const ROOM_FOR_FOUR = '(min-width: 1400px) and (min-height: 900px)';

/**
 * The decks as they are played, after rekordbox: the waves across the window (the zoom of the
 * two decks one against the other to line up their beats, each deck's whole track outside
 * them, A over and B under), then the console: a deck, the mixer, the same deck. With four
 * decks, the four zooms are stacked, and the console has two rows of decks, lower, around a
 * mixer of four channels; on a small window it shows two decks at a time, the letter of each
 * zoom bringing its controls. A setting moved on a controller shows over the waves a moment.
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
  /** More decks than two: their waves are stacked. */
  protected readonly stacked = computed(() => this.layer.count() > 1);
  private readonly room = mediaMatches(ROOM_FOR_FOUR);
  /** The decks whose controls are shown: all of them where there is room, else a layer. */
  protected readonly shown = computed(() => (this.room() ? this.layer.all() : this.layer.decks()));
  /** Where the whole tracks are: over and under the zooms of two decks; of four, on the deck each
   * is of, or under its zoom where no deck is shown: side by side they would be read for one
   * another. */
  protected readonly whole = computed<'around' | 'decks' | 'under' | null>(() => {
    if (!this.view.overviews() || this.wavesElsewhere()) return null;
    if (this.stacked() && this.apart() === 'waves') return 'under';
    return this.shown().length > 2 ? 'decks' : 'around';
  });
  protected readonly letter = deckLetter;
  /** The waves are on a screen of their own, alone: not shown twice. */
  protected readonly wavesElsewhere = computed(
    () =>
      this.apart() === null &&
      this.screens.open() &&
      this.preferences.ui().decksContent === 'waves',
  );
}

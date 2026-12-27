import { NgTemplateOutlet } from '@angular/common';
import { Component, computed, inject, input } from '@angular/core';
import { mediaMatches } from '../../../core/orientation';
import type { DecksContent } from '../../../core/models/backend';
import { TPipe } from '../../../core/i18n/t.pipe';
import { LayerService } from '../../../core/services/layer.service';
import { PreferencesService } from '../../../core/services/preferences.service';
import { ScreensService } from '../../../core/services/screens.service';
import { ViewService } from '../../../core/services/view.service';
import { dragSize } from '../../../shared/resize';
import { deckLetter } from '../../../shared/time';
import { DeckDrop } from '../../deck/deck-drop/deck-drop';
import { DeckDropTarget } from '../../deck/deck-drop/deck-drop-target';
import { DeckWaveform } from '../../deck/deck-waveform/deck-waveform';
import { SettingMoved } from '../../../shared/setting-moved/setting-moved';
import { ConsoleMixer } from '../console-mixer/console-mixer';
import { DeckHead } from '../deck-head/deck-head';
import { DeckPads } from '../deck-pads/deck-pads';
import { DeckPlay } from '../deck-play/deck-play';
import { DeckStems } from '../deck-stems/deck-stems';
import { LayerKeys } from '../layer-keys/layer-keys';

/** The least window that shows the controls of four decks and a library to choose from. */
const ROOM_FOR_FOUR = '(min-width: 1400px) and (min-height: 900px)';

/** The least height of a zoom resized, and what the library keeps under the decks (px). */
const LEAST_ZOOM = 36;
const LEAST_LIBRARY = 130;

/**
 * The decks as they are played, after rekordbox: the waves across the window (the zooms of the
 * decks one against the other to line up their beats), then the console: a deck with its whole
 * track, the mixer, the same deck. With four decks, the console has two rows of decks, lower,
 * around a mixer of four channels; on a small window it shows two decks at a time, the letter of
 * each zoom bringing its controls, as the keys of the mixer do, or those between the decks where
 * the mixer is put away. The line under the waves makes them all lower or higher, the console
 * moving with it and the library taking the rest. A setting moved on a controller shows over the
 * waves a moment.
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
    DeckDrop,
    DeckDropTarget,
    DeckHead,
    DeckPads,
    DeckPlay,
    DeckStems,
    DeckWaveform,
    LayerKeys,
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
  /** Some decks are in a layer not shown. */
  protected readonly layered = computed(() => this.shown().length < this.layer.all().length);
  /** Where the whole tracks are: on the deck each is of; where no deck is shown, over and under
   * the zooms of two, or each under its zoom with four. */
  protected readonly whole = computed<'around' | 'decks' | 'under' | null>(() => {
    if (!this.view.overviews() || this.wavesElsewhere()) return null;
    if (this.apart() !== 'waves') return 'decks';
    return this.stacked() ? 'under' : 'around';
  });
  /** The height the DJ gave to each zoom; on a screen of their own they take what there is. */
  protected readonly zoom = computed(() =>
    this.apart() === null ? this.view.waveHeight(this.layer.all().length) : null,
  );
  protected readonly letter = deckLetter;
  /** The waves are on a screen of their own, alone: not shown twice. */
  protected readonly wavesElsewhere = computed(
    () =>
      this.apart() === null &&
      this.screens.open() &&
      this.preferences.ui().decksContent === 'waves',
  );

  protected resizeWaves(event: PointerEvent, waves: HTMLElement) {
    const decks = this.layer.all().length;
    const from = waves.offsetHeight;
    const library = document.querySelector<HTMLElement>('.library')?.offsetHeight ?? 0;
    const most = Math.max((from + library - LEAST_LIBRARY) / decks, LEAST_ZOOM);
    dragSize(event, from, 'y', (height) =>
      this.view.resizeWaves(decks, Math.min(Math.max(height / decks, LEAST_ZOOM), most)),
    );
  }
}

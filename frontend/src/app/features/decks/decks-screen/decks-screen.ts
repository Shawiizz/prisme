import { Component, computed, inject } from '@angular/core';
import { LayerService } from '../../../core/services/layer.service';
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
 * them, A over and B under), then the console: a deck, the mixer, the same deck. A setting
 * moved on a controller shows over the waves a moment.
 */
@Component({
  selector: 'app-decks-screen',
  templateUrl: './decks-screen.html',
  styleUrl: './decks-screen.scss',
  imports: [
    ConsoleMixer,
    DeckDropTarget,
    DeckHead,
    DeckPads,
    DeckPlay,
    DeckStems,
    DeckWaveform,
    SettingMoved,
  ],
})
export class DecksScreen {
  protected readonly layer = inject(LayerService);
  protected readonly view = inject(ViewService);
  protected readonly decks = this.layer.decks;
  protected readonly first = computed(() => this.decks()[0]);
  protected readonly second = computed(() => this.decks()[1]);
  protected readonly letter = deckLetter;
}

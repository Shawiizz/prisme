import { Component, computed, inject, input } from '@angular/core';
import { deckReadouts } from '../../../core/deck-readouts';
import { TPipe } from '../../../core/i18n/t.pipe';
import { EngineService } from '../../../core/services/engine.service';
import { LayerService } from '../../../core/services/layer.service';
import { KeyChip } from '../../../shared/key-chip/key-chip';
import { deckLetter } from '../../../shared/time';
import { DeckDrop } from '../../deck/deck-drop/deck-drop';
import { DeckDropTarget } from '../../deck/deck-drop/deck-drop-target';
import { DeckWaveform } from '../../deck/deck-waveform/deck-waveform';

/**
 * A deck reduced to one line, while the library is enlarged: whether it plays, what it plays,
 * where it is in the track, and the three figures read from afar. A track dragged onto it is
 * loaded there.
 */
@Component({
  selector: 'app-deck-line',
  templateUrl: './deck-line.html',
  styleUrl: './deck-line.scss',
  hostDirectives: [{ directive: DeckDropTarget, inputs: ['appDeckDropTarget: deck'] }],
  imports: [DeckDrop, DeckWaveform, KeyChip, TPipe],
})
export class DeckLine {
  readonly deck = input.required<number>();

  private readonly readouts = deckReadouts(this.deck);
  protected readonly track = this.readouts.track;
  protected readonly status = this.readouts.status;
  protected readonly remaining = this.readouts.remaining;
  protected readonly ending = this.readouts.ending;
  protected readonly bpm = this.readouts.bpm;
  protected readonly key = this.readouts.key;
  protected readonly letter = computed(() => deckLetter(this.deck()));
}

/** The decks of the layer shown, one line each. */
@Component({
  selector: 'app-deck-lines',
  template: `
    @for (deck of layer.decks(); track deck) {
      <app-deck-line [deck]="deck" />
    }
  `,
  styles: `
    :host {
      display: grid;
      grid-template-columns:
        auto fit-content(260px) minmax(0, 1fr)
        max-content max-content max-content;
      grid-auto-rows: 1fr;
      align-items: stretch;
      column-gap: 16px;
      padding: 5px 18px;
      background: var(--pr-base);
      border-bottom: 1px solid var(--pr-line);
    }
  `,
  imports: [DeckLine],
})
export class DeckLines {
  protected readonly layer = inject(LayerService);
  protected readonly engine = inject(EngineService);
}

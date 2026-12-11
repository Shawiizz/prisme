import { Component, booleanAttribute, inject, input } from '@angular/core';
import { EngineService } from '../../../core/services/engine.service';
import { NowDeck } from '../../../shell/now-playing/now-playing';
import { DeckDropTarget } from '../deck-drop/deck-drop-target';
import { DeckWaveform } from '../deck-waveform/deck-waveform';

/** A deck reduced to what it plays and its waveform: no keys, no faders, a controller has
 * them. A track dragged onto it is loaded there. */
@Component({
  selector: 'app-deck-strip',
  template: `
    <app-now-deck [deck]="deck()" />
    <app-deck-waveform [deck]="deck()" [compact]="small()" />
  `,
  styles: `
    :host {
      display: grid;
      grid-template-rows: auto minmax(0, 1fr);
      min-width: 0;
      min-height: 0;
      border: 1px solid var(--pr-line);
      border-radius: var(--pr-radius);
      background: var(--pr-base);
      overflow: hidden;
    }
    app-now-deck {
      padding-block: 6px 8px;
    }
    // small: what plays beside its waveform, which keeps the strip's whole height
    :host(.small) {
      grid-template-columns: clamp(300px, 34%, 480px) minmax(0, 1fr);
      grid-template-rows: minmax(0, 1fr);
      app-now-deck {
        border-right: 1px solid var(--pr-line);
      }
    }
    :host(.dropping) {
      outline: 1px solid var(--pr-light);
      outline-offset: 2px;
    }
  `,
  host: { '[class.small]': 'small()' },
  hostDirectives: [{ directive: DeckDropTarget, inputs: ['appDeckDropTarget: deck'] }],
  imports: [DeckWaveform, NowDeck],
})
export class DeckStrip {
  readonly deck = input.required<number>();
  /** Small, over the library: the overview of the track a thin line. */
  readonly small = input(false, { transform: booleanAttribute });
}

/** The decks as their waveforms: over the whole window, as large as it lets them be, or small
 * above the library, two by two for four decks. */
@Component({
  selector: 'app-deck-strips',
  template: `
    @for (deck of decks(); track deck) {
      <app-deck-strip [deck]="deck" [small]="small()" />
    }
  `,
  styles: `
    :host {
      display: grid;
      grid-auto-rows: minmax(0, 1fr);
      gap: 6px;
      min-height: 0;
    }
    :host(:not(.small)) {
      flex: 1;
      padding-bottom: var(--pr-space-2);
    }
    :host(.small) {
      grid-auto-rows: 84px;
      &.four {
        grid-template-columns: repeat(2, minmax(0, 1fr));
        grid-auto-rows: 76px;
      }
    }
  `,
  host: { '[class.small]': 'small()', '[class.four]': 'decks().length > 2' },
  imports: [DeckStrip],
})
export class DeckStrips {
  /** Small, above the library. */
  readonly small = input(false, { transform: booleanAttribute });
  protected readonly decks = inject(EngineService).deckIndexes;
}

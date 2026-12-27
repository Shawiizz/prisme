import { Component, computed, inject } from '@angular/core';
import { TPipe } from '../../../core/i18n/t.pipe';
import { LayerService, PER_LAYER } from '../../../core/services/layer.service';
import { deckLetter } from '../../../shared/time';

/** The keys that choose the two decks shown, A B or C D: the one lit is on the screen. */
@Component({
  selector: 'app-layer-keys',
  template: `
    @for (decks of keys(); track $index) {
      <button
        class="pr-btn"
        data-assign-opens
        [class.is-on]="$index === layers.layer()"
        [attr.aria-pressed]="$index === layers.layer()"
        [attr.aria-label]="'Show decks {decks}' | t: { decks }"
        (click)="layers.choose($index)"
      >
        {{ decks }}
      </button>
    }
  `,
  styleUrl: './layer-keys.scss',
  imports: [TPipe],
})
export class LayerKeys {
  protected readonly layers = inject(LayerService);
  /** The letters of each layer's decks. */
  protected readonly keys = computed(() => {
    const letters = this.layers.all().map(deckLetter);
    return Array.from({ length: this.layers.count() }, (_, layer) =>
      letters.slice(layer * PER_LAYER, (layer + 1) * PER_LAYER).join(' '),
    );
  });
}

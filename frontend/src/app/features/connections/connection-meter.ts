import { Component, computed, inject, input } from '@angular/core';
import { EngineService } from '../../core/services/engine.service';
import { t } from '../../core/i18n/i18n';
import { sameSegments, segments } from '../../shared/meter';
import { deckLetter } from '../../shared/time';
import type { PortMeter } from '../../core/models/backend';

/** The level of the master or of a deck, in segments as the mixer shows it. It is drawn again
 * only when a segment changes. */
@Component({
  selector: 'app-connection-meter',
  template: `
    @for (segment of lit(); track $index) {
      <i [class]="segment"></i>
    }
  `,
  host: {
    class: 'pr-meter',
    '[class.pr-meter--vertical]': 'vertical()',
    '[title]': 'title()',
  },
})
export class ConnectionMeter {
  readonly meter = input.required<PortMeter>();
  readonly count = input(14);
  readonly vertical = input(false);

  private readonly engine = inject(EngineService);
  protected readonly title = computed(() => {
    const meter = this.meter();
    return meter.kind === 'master'
      ? t('Master level')
      : t('Level of deck {deck}: red where it clips', { deck: deckLetter(meter.deck) });
  });
  private readonly level = computed(() => {
    const meters = this.engine.status()?.meters;
    const meter = this.meter();
    return meter.kind === 'master' ? meters?.main : meters?.decks[meter.deck];
  });
  protected readonly lit = computed(() => segments(this.level(), this.count()), {
    equal: sameSegments,
  });
}

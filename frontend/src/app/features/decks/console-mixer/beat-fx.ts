import { Component, computed, inject } from '@angular/core';
import { EFFECT_NAMES } from '../../../core/effects';
import { TPipe } from '../../../core/i18n/t.pipe';
import { EngineService } from '../../../core/services/engine.service';
import { MixerService } from '../../../core/services/mixer.service';
import { AssignTarget } from '../../../shared/assign/assign';
import { formatBeats } from '../../../shared/beats';
import { deckLetter } from '../../../shared/time';

/**
 * What a controller's effect section plays, as on its display: the effect, which its key turns on
 * and off, its period and its level, then the decks it is on, or the master.
 */
@Component({
  selector: 'app-beat-fx',
  template: `
    <button
      class="pr-btn effect"
      [class.is-on]="effect().enabled"
      [attr.aria-pressed]="effect().enabled"
      appAssignControl="unit.fx"
      [title]="'Effect {n} on / off' | t: { n: 1 }"
      (click)="engine.turn('unit.fx', !effect().enabled)"
    >
      {{ name() }}
    </button>
    <span class="beats">{{ beats() }}</span>
    <span
      class="level"
      role="meter"
      aria-valuemin="0"
      aria-valuemax="1"
      [attr.aria-label]="'Effect {n} level' | t: { n: 1 }"
      [attr.aria-valuenow]="effect().mix"
    >
      <i [style.width.%]="effect().mix * 100"></i>
    </span>
    @for (place of places(); track place) {
      <span class="place">{{ place }}</span>
    }
  `,
  styleUrl: './beat-fx.scss',
  imports: [AssignTarget, TPipe],
})
export class BeatFx {
  protected readonly engine = inject(EngineService);
  private readonly unit = inject(MixerService).unit;
  protected readonly effect = computed(() => this.unit().slots[0]);
  protected readonly name = computed(() => EFFECT_NAMES[this.effect().kind]());
  protected readonly beats = computed(() => formatBeats(this.effect().beats));
  /** What it is played on: the letters of the decks, or the master. */
  protected readonly places = computed(() => {
    const { master, decks } = this.unit();
    const letters = this.engine.deckIndexes().filter((deck) => decks[deck]);
    return [...letters.map(deckLetter), ...(master ? ['MASTER'] : [])];
  });
}

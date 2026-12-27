import { Component, computed, inject, input } from '@angular/core';
import { TPipe } from '../../../core/i18n/t.pipe';
import { EngineService } from '../../../core/services/engine.service';
import { MixerService } from '../../../core/services/mixer.service';
import { deckLetter } from '../../../shared/time';
import { sameSegments, segments } from '../../../shared/meter';

/** Segments of a deck's level. */
const LEVEL_SEGMENTS = 16;

/**
 * What a mixer tells while it is played by hand elsewhere: the level of each deck, and where
 * the crossfader stands. Nothing here is touched: the faders are on the table or the
 * controller.
 */
@Component({
  selector: 'app-mini-mixer',
  imports: [TPipe],
  template: `
    <div class="channels">
      @for (deck of decks(); track deck) {
        <div class="channel">
          <span class="pr-label">{{ letter(deck) }}</span>
          <div
            class="pr-meter pr-meter--vertical"
            [title]="'Level of deck {deck}: red where it clips' | t: { deck: letter(deck) }"
          >
            @for (segment of levels()[$index]; track $index) {
              <i [class]="segment"></i>
            }
          </div>
        </div>
      }
    </div>
    @if (mixer.internal()) {
      <div class="crossfader"><i [style.left.%]="crossfader() * 100"></i></div>
    }
  `,
  styles: `
    :host {
      display: grid;
      grid-template-rows: minmax(0, 1fr) auto;
      min-height: 0;
      overflow: hidden;
      padding: 12px 18px 10px;
      border-inline: 1px solid var(--pr-line);
      background: var(--pr-void);
    }
    .channels {
      display: flex;
      justify-content: space-around;
      min-height: 0;
    }
    .channel {
      display: grid;
      grid-template-rows: auto minmax(0, 1fr);
      justify-items: center;
      gap: 6px;
      min-height: 0;
    }
    .pr-meter--vertical {
      height: 100%;
    }
    .crossfader {
      position: relative;
      height: 22px;
      margin-top: 8px;
      &::before {
        content: '';
        position: absolute;
        inset: 10px 0 auto;
        height: 2px;
        background: var(--pr-line-2);
      }
      i {
        position: absolute;
        top: 3px;
        width: 14px;
        height: 16px;
        margin-left: -7px;
        border-radius: 2px;
        background: var(--pr-light);
      }
    }
  `,
})
export class MiniMixer {
  /** The decks shown, left to right. */
  readonly decks = input.required<number[]>();

  private readonly engine = inject(EngineService);
  protected readonly mixer = inject(MixerService);
  protected readonly letter = deckLetter;
  protected readonly crossfader = computed(() => this.mixer.knobs().crossfader.at);
  /** The segments of each deck shown, drawn again only when one changes. */
  protected readonly levels = computed(
    () =>
      this.decks().map((deck) =>
        segments(this.engine.status()?.meters.decks[deck], LEVEL_SEGMENTS),
      ),
    { equal: (a, b) => a.length === b.length && a.every((s, i) => sameSegments(s, b[i])) },
  );
}

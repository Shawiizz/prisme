import { booleanAttribute, Component, computed, inject, input } from '@angular/core';
import { TPipe } from '../../../core/i18n/t.pipe';
import { EngineService } from '../../../core/services/engine.service';
import { FileDropService } from '../../../core/services/file-drop.service';
import { TrackDragService } from '../../../core/services/track-drag.service';
import { deckLetter } from '../../../shared/time';

/**
 * What a track dragged does on a deck, told over the deck and its waveform while it is dragged,
 * from the library or the file manager: both lit under the pointer, over either, and the other
 * decks shut off. Its host is where the deck takes the drop (`appDeckDropTarget`).
 */
@Component({
  selector: 'app-deck-drop',
  template: `
    @if (dragged()) {
      <div class="target" [class.over]="over()" [class.aside]="aside()" animate.enter="pr-fade-in">
        <div class="what">
          <span class="load">
            <svg viewBox="0 0 24 24" aria-hidden="true">
              <path d="M5 20h14" />
              <path class="arrow" d="M12 4v11M7 10l5 5 5-5" />
            </svg>
            {{ 'Load on {deck}' | t: { deck: letter() } }}
          </span>
          @if (title(); as title) {
            <small>{{ 'Replaces {title}' | t: { title } }}</small>
          }
        </div>
      </div>
    }
  `,
  styles: `
    :host {
      display: contents;
    }
    .target {
      position: absolute;
      inset: 0;
      z-index: 3;
      container-type: size;
      display: grid;
      place-items: center;
      padding: 0 var(--pr-space-3);
      border: 1.5px dashed var(--pr-line-2);
      border-radius: var(--pr-radius);
      background: color-mix(in srgb, var(--pr-void) 86%, transparent);
      color: var(--pr-text-2);
      font-weight: 600;
      letter-spacing: 0.02em;
      transition:
        background-color var(--pr-fast),
        border-color var(--pr-fast);
    }
    // the music goes on under it: seen until the pointer is on a deck
    :host(.wave) .target {
      border-radius: 0;
      background: transparent;
      &:not(.over) .what {
        display: none;
      }
    }
    // the deck under the pointer, framed; the others shut off
    .over,
    :host(.wave) .over {
      border: 2px solid var(--pr-light);
      background: color-mix(in srgb, var(--pr-void) 86%, transparent);
      color: var(--pr-text);
    }
    .aside,
    :host(.wave) .aside {
      border-color: transparent;
      background: var(--pr-scrim);
      .what {
        visibility: hidden;
      }
    }
    .what {
      display: grid;
      justify-items: center;
      gap: 5px;
      min-width: 0;
      max-width: 100%;
    }
    .load {
      display: inline-flex;
      align-items: center;
      gap: 8px;
      font-size: 15px;
    }
    svg {
      width: 18px;
      height: 18px;
      fill: none;
      stroke: currentColor;
      stroke-width: 1.6;
      stroke-linecap: round;
      stroke-linejoin: round;
    }
    .over .arrow {
      animation: fall 0.45s ease-in-out infinite alternate;
    }
    @keyframes fall {
      from {
        transform: translateY(-3px);
      }
      to {
        transform: translateY(1px);
      }
    }
    small {
      max-width: 100%;
      overflow: hidden;
      white-space: nowrap;
      text-overflow: ellipsis;
      font-weight: 400;
      font-size: var(--pr-size-small);
      color: var(--pr-text-2);
    }
    // a line high: what is replaced beside what is done
    @container (height < 64px) {
      .what {
        grid-auto-flow: column;
        align-items: baseline;
        gap: 12px;
      }
    }
    @media (prefers-reduced-motion: reduce) {
      .over .arrow {
        animation: none;
      }
    }
  `,
  host: { '[class.wave]': 'wave()' },
  imports: [TPipe],
})
export class DeckDrop {
  readonly deck = input.required<number>();
  /** Over the deck's waveform, not its controls. */
  readonly wave = input(false, { transform: booleanAttribute });
  private readonly files = inject(FileDropService);
  private readonly track = inject(TrackDragService);
  private readonly engine = inject(EngineService);
  protected readonly letter = computed(() => deckLetter(this.deck()));
  protected readonly title = computed(() => this.engine.tracks()[this.deck()]?.title ?? null);
  protected readonly dragged = computed(
    () => this.track.dragged() || !!this.files.dragged()?.audio,
  );
  /** The deck a drop would load, whichever way the track comes. */
  private readonly target = computed(() => {
    const over = this.files.over();
    return over?.kind === 'deck' ? over.deck : this.track.over();
  });
  protected readonly over = computed(() => this.target() === this.deck());
  protected readonly aside = computed(() => this.target() !== null && !this.over());
}

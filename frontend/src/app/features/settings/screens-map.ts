import { Component, computed, inject } from '@angular/core';
import { ScreensService, numbered } from '../../core/services/screens.service';
import { TPipe } from '../../core/i18n/t.pipe';

/** The most the map takes of the row (CSS px): the screens drawn to scale within it. */
const MAP_PX = { width: 280, height: 120 };

/**
 * The screens as the system lays them out, numbered as read, the one chosen for the decks lit:
 * a click on one puts the decks' window there. The one the main window is on cannot be chosen.
 */
@Component({
  selector: 'app-screens-map',
  imports: [TPipe],
  host: { role: 'radiogroup' },
  template: `
    <div class="map" [style.width.px]="map().width" [style.height.px]="map().height">
      @for (box of map().boxes; track box.screen.id) {
        <button
          class="screen"
          role="radio"
          [class.is-on]="screens.chosen() === box.screen.id"
          [attr.aria-checked]="screens.chosen() === box.screen.id"
          [disabled]="box.screen.main"
          [style.left.px]="box.left"
          [style.top.px]="box.top"
          [style.width.px]="box.width"
          [style.height.px]="box.height"
          [title]="
            box.screen.main
              ? ('The main window is on this screen: move it to another first' | t)
              : ('Decks on screen {n} ({width} × {height})'
                | t: { n: box.number, width: box.screen.width, height: box.screen.height })
          "
          (click)="screens.choose(box.screen.id)"
        >
          <span class="number pr-num">{{ box.number }}</span>
          <span class="size pr-num">{{ box.screen.width }} × {{ box.screen.height }}</span>
          @if (screens.chosen() === box.screen.id) {
            <span class="what">{{ 'Decks' | t }}</span>
          } @else if (box.screen.main) {
            <span class="what">Prisme</span>
          }
        </button>
      }
    </div>
    <button
      class="pr-btn pr-btn--sm"
      [disabled]="screens.chosen() === null"
      (click)="screens.choose(null)"
    >
      {{ 'None' | t }}
    </button>
  `,
  styles: `
    :host {
      display: flex;
      flex-direction: column;
      align-items: flex-end;
      gap: var(--pr-space-2);
    }
    .map {
      position: relative;
    }
    .screen {
      position: absolute;
      display: grid;
      place-content: center;
      gap: 2px;
      padding: 0;
      overflow: hidden;
      border: 1px solid var(--pr-line-2);
      border-radius: 3px;
      background: var(--pr-raise);
      color: var(--pr-text-2);
      cursor: pointer;
      .number {
        font: 600 15px / 1 var(--pr-font);
      }
      .size,
      .what {
        font-size: 10px;
        color: var(--pr-text-3);
      }
      &:hover:not(:disabled, .is-on) {
        background: var(--pr-raise-2);
        color: var(--pr-text);
      }
      &:disabled {
        cursor: default;
        opacity: 0.7;
      }
      &.is-on {
        background: var(--pr-light);
        border-color: var(--pr-light);
        color: var(--pr-on-light);
        .size,
        .what {
          color: var(--pr-on-light);
        }
      }
    }
  `,
})
export class ScreensMap {
  protected readonly screens = inject(ScreensService);

  protected readonly map = computed(() => {
    const screens = this.screens.screens();
    if (screens.length === 0) return { width: 0, height: 0, boxes: [] };
    const left = Math.min(...screens.map((s) => s.x));
    const top = Math.min(...screens.map((s) => s.y));
    const right = Math.max(...screens.map((s) => s.x + s.width));
    const bottom = Math.max(...screens.map((s) => s.y + s.height));
    const scale = Math.min(MAP_PX.width / (right - left), MAP_PX.height / (bottom - top));
    const at = (v: number) => Math.round(v * scale);
    return {
      width: at(right - left),
      height: at(bottom - top),
      boxes: numbered(screens).map(({ screen, number }) => ({
        screen,
        number,
        left: at(screen.x - left),
        top: at(screen.y - top),
        // apart by a line, as the system draws them
        width: at(screen.width) - 2,
        height: at(screen.height) - 2,
      })),
    };
  });
}

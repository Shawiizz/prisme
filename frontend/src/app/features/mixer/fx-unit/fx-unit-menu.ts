import { Component, inject, signal } from '@angular/core';
import { FxService } from '../../../core/services/fx.service';
import { TPipe } from '../../../core/i18n/t.pipe';
import { overlay } from '../../../shared/overlay';
import { FxUnit } from './fx-unit';

/**
 * The key of the unit of effects, lit while an effect of it plays somewhere, and the unit
 * under it while asked for: open beside the decks, which the DJ keeps playing, until the key is
 * pressed again or Escape.
 */
@Component({
  selector: 'app-fx-unit-menu',
  template: `
    <button
      class="pr-btn pr-btn--sm key"
      [class.is-on]="open()"
      [class.playing]="fx.unitPlaying()"
      [attr.aria-expanded]="open()"
      (click)="open.set(!open())"
      [title]="'Effect unit, on the master or on the decks chosen' | t"
    >
      FX
    </button>
    @if (open()) {
      <app-fx-unit class="menu pr-popover" animate.enter="pr-pop-in" animate.leave="pr-pop-out" />
    }
  `,
  styles: `
    :host {
      position: relative;
      flex: none;
    }
    .key {
      padding: 0 8px;
      font: 600 10.5px / 1 var(--pr-font);
      letter-spacing: 0.06em;
    }
    // an effect of the unit heard: a bar under the key
    .key.playing {
      box-shadow: inset 0 -2px 0 var(--pr-light);
    }
    .menu {
      position: absolute;
      top: calc(100% + 6px);
      right: 0;
      z-index: 20;
      width: 340px;
      padding: var(--pr-space-3);
      box-shadow: 0 16px 40px var(--pr-shadow);
    }
  `,
  imports: [FxUnit, TPipe],
})
export class FxUnitMenu {
  protected readonly fx = inject(FxService);
  protected readonly open = signal(false);

  constructor() {
    overlay(this.open, () => this.open.set(false));
  }
}

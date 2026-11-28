import { Component, inject, input } from '@angular/core';
import { EngineService } from '../../../core/services/engine.service';
import { TPipe } from '../../../core/i18n/t.pipe';
import { Press } from '../../../shared/press';
import { AssignTarget, deckAction } from '../../../shared/assign/assign';

/** A deck pushed faster or held back, more and more while held, as Serato's − and +. */
@Component({
  selector: 'app-push-keys',
  template: `
    <button
      class="pr-btn pr-btn--lg"
      [appAssign]="action('push.slower')"
      (press)="engine.press(deck(), 'push.slower')"
      (release)="engine.press(deck(), 'push.slower', false)"
      [title]="'Slower and slower while held, then backwards' | t"
    >
      <svg viewBox="0 0 16 16" aria-hidden="true"><path d="M8 3L3 8l5 5M13 3L8 8l5 5" /></svg>
    </button>
    <button
      class="pr-btn pr-btn--lg"
      [appAssign]="action('push.faster')"
      (press)="engine.press(deck(), 'push.faster')"
      (release)="engine.press(deck(), 'push.faster', false)"
      [title]="'Faster and faster while held' | t"
    >
      <svg viewBox="0 0 16 16" aria-hidden="true"><path d="M8 3l5 5-5 5M3 3l5 5-5 5" /></svg>
    </button>
  `,
  styles: `
    :host {
      flex: none;
      display: flex;
      gap: 2px;
    }
    .pr-btn {
      width: var(--push-key-width, 26px);
      height: var(--push-key-height, var(--pr-h-lg));
      padding: 0;
    }
    svg {
      width: 12px;
      height: 12px;
      fill: none;
      stroke: currentColor;
      stroke-width: 1.6;
      stroke-linecap: round;
      stroke-linejoin: round;
    }
  `,
  imports: [AssignTarget, Press, TPipe],
})
export class PushKeys {
  readonly deck = input.required<number>();
  protected readonly engine = inject(EngineService);

  protected action(name: string): string {
    return deckAction(this.deck(), name);
  }
}

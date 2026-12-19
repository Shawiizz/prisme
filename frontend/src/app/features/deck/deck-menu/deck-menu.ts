import {
  Component,
  ElementRef,
  computed,
  effect,
  inject,
  input,
  signal,
  untracked,
} from '@angular/core';
import { DeckMenuService } from './deck-menu.service';
import { PerformanceService } from '../../../core/services/performance.service';
import { EngineService } from '../../../core/services/engine.service';
import { TPipe } from '../../../core/i18n/t.pipe';
import { Dismiss, overlay } from '../../../shared/overlay';
import { Popover, popoverAt } from '../../../shared/popover';
import { DeckOptions } from '../deck-options/deck-options';
import { AssignTarget, deckAction } from '../../../shared/assign/assign';

/** What a deck does now and then, off the deck until asked for (see `DeckOptions`); what of
 * it is on and changes what is heard shows beside it, a press away from off. The menu opens
 * under its key, or where the deck is right-clicked. */
@Component({
  selector: 'app-deck-menu',
  template: `
    @if (reversed()) {
      <button
        class="pr-btn pr-btn--sm is-on"
        [appAssign]="action('reverse')"
        [title]="'The track plays backwards: press to play it forwards' | t"
        (click)="performance.setReverse(deck(), false)"
      >
        REV
      </button>
    }
    @if (muted()) {
      <button
        class="pr-btn pr-btn--sm is-on"
        [appAssign]="action('mute')"
        [title]="'The channel is muted: press to hear it again' | t"
        (click)="engine.setMute(deck(), false)"
      >
        MUTE
      </button>
    }
    @if (at(); as at) {
      <!-- the menu opened while assigning, its keys given theirs; the veil closes it -->
      <div
        class="pr-veil"
        data-assign-ui
        (dismiss)="close()"
        (contextmenu)="$event.preventDefault(); close()"
      ></div>
      <app-deck-options
        class="menu pr-popover"
        animate.enter="pr-pop-in"
        animate.leave="pr-pop-out"
        [style.left.px]="at.left"
        [style.right.px]="at.right"
        [style.top.px]="at.top"
        [style.bottom.px]="at.bottom"
        [deck]="deck()"
        (ejected)="close()"
      />
    }
  `,
  styles: `
    :host {
      position: relative;
      flex: none;
      display: flex;
      align-items: center;
      gap: var(--pr-space-1);
    }
    .pr-btn {
      height: 18px;
      padding: 0 6px;
      font: 600 10px / 1 var(--pr-font);
      letter-spacing: 0.04em;
    }
    .menu {
      position: fixed;
      width: 264px;
      max-height: calc(100dvh - 2 * var(--pr-space-2));
      overflow-y: auto;
      padding: var(--pr-space-1) var(--pr-space-3);
      box-shadow: 0 16px 40px var(--pr-shadow);
    }
  `,
  imports: [DeckOptions, Dismiss, TPipe, AssignTarget],
})
export class DeckMenu {
  readonly deck = input.required<number>();
  /** The action `name` of this deck, for the assigning mode. */
  protected action(name: string): string {
    return deckAction(this.deck(), name);
  }
  /** Where the menu is open. */
  protected readonly at = signal<Popover | null>(null);
  protected readonly performance = inject(PerformanceService);
  protected readonly engine = inject(EngineService);
  private readonly host = inject<ElementRef<HTMLElement>>(ElementRef).nativeElement;
  /** The track plays backwards: not one its record holds in place, which keeps it going its
   * way. */
  protected readonly reversed = computed(() => {
    const status = this.engine.deckStatus(this.deck());
    return (status?.reverse ?? false) && (status?.canMove ?? false);
  });
  protected readonly muted = computed(() => this.engine.decks()[this.deck()].mute);

  private readonly requests = inject(DeckMenuService);

  constructor() {
    effect(() => {
      const ask = this.requests.asked();
      if (ask?.deck === this.deck()) untracked(() => this.place(popoverAt(ask.x, ask.y)));
    });
    overlay(
      () => this.at() !== null,
      () => this.close(),
    );
  }

  /** Opens the menu at the pointer (a right click on the deck, a click on its cover). */
  openAt(event: MouseEvent) {
    event.preventDefault();
    this.place(popoverAt(event.clientX, event.clientY));
  }

  protected close() {
    this.at.set(null);
  }

  /** The decks drawn at the scale of a screen below zoom the menu's offsets too. */
  private place(at: Popover) {
    const zoom = this.host.currentCSSZoom;
    const unzoomed = (px: number | null) => (px === null ? null : px / zoom);
    this.at.set({
      left: unzoomed(at.left),
      right: unzoomed(at.right),
      top: unzoomed(at.top),
      bottom: unzoomed(at.bottom),
    });
  }
}

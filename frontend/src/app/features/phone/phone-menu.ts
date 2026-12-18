import { Component, output, viewChild } from '@angular/core';
import { TPipe } from '../../core/i18n/t.pipe';
import { Dismiss, overlay } from '../../shared/overlay';
import { Sheet } from '../../shared/sheet';

/** What the menu leads to. */
export type PhoneMenuEntry = 'library' | 'settings' | 'search';

/**
 * What is touched before the set, not during it, risen from the strip's key: the library, the
 * settings and the search over every action, track and setting.
 */
@Component({
  selector: 'app-phone-menu',
  template: `
    <div class="pr-veil pr-veil--dim" animate.enter="pr-fade-in" (dismiss)="sheet.close()"></div>
    <nav
      class="pr-sheet panel"
      prSheet
      #sheet="prSheet"
      (dismissed)="closed.emit()"
      animate.enter="pr-rise-in"
      [attr.aria-label]="'Menu' | t"
    >
      <button class="grip" (click)="sheet.close()" [attr.aria-label]="'Close' | t"></button>
      <button class="entry" (click)="pick('library')">
        <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M4 6h16M4 12h16M4 18h10" /></svg>
        {{ 'Library' | t }}
      </button>
      <button class="entry" (click)="pick('settings')">
        <svg viewBox="0 0 24 24" aria-hidden="true">
          <path d="M5 4v6M5 14v6M12 4v2M12 10v10M19 4v10M19 18v2M3 12h4M10 8h4M17 16h4" />
        </svg>
        {{ 'Settings' | t }}
      </button>
      <button class="entry" (click)="pick('search')">
        <svg viewBox="0 0 24 24" aria-hidden="true">
          <circle cx="10.5" cy="10.5" r="6.5" />
          <path d="M16 16l5 5" />
        </svg>
        {{ 'Search actions, tracks, settings…' | t }}
      </button>
    </nav>
  `,
  styles: `
    .panel {
      display: grid;
      max-height: 92%;
      padding: 0 var(--pr-space-4) calc(var(--pr-space-4) + env(safe-area-inset-bottom));
    }
    .grip {
      display: block;
      width: 100%;
      height: 20px;
      padding: 0;
      border: 0;
      background: none;
      &::after {
        content: '';
        display: block;
        width: 36px;
        height: 3px;
        margin: 0 auto;
        background: var(--pr-line-2);
      }
    }
    .entry {
      display: flex;
      align-items: center;
      gap: var(--pr-space-4);
      min-height: 56px;
      padding: 0;
      border: 0;
      background: none;
      font: inherit;
      font-size: var(--pr-size-track);
      color: var(--pr-text);
      text-align: start;
      & + .entry {
        border-top: 1px solid var(--pr-line);
      }
      svg {
        flex: none;
        width: 22px;
        height: 22px;
        fill: none;
        stroke: var(--pr-text-2);
        stroke-width: 1.5;
        stroke-linecap: round;
        stroke-linejoin: round;
      }
    }
    // sideways the menu keeps to the middle
    @media (orientation: landscape) {
      .panel {
        left: 20%;
        right: 20%;
        border-inline: 1px solid var(--pr-line-2);
      }
    }
  `,
  imports: [Dismiss, Sheet, TPipe],
})
export class PhoneMenu {
  readonly picked = output<PhoneMenuEntry>();
  readonly closed = output<void>();
  private readonly sheet = viewChild.required(Sheet);

  constructor() {
    overlay(
      () => true,
      () => this.sheet().close(),
    );
  }

  protected pick(entry: PhoneMenuEntry) {
    this.picked.emit(entry);
    this.sheet().close();
  }
}

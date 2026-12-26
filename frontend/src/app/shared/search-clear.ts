import { Component, input } from '@angular/core';
import { TPipe } from '../core/i18n/t.pipe';
import { CloseMark } from './close-mark';

/** The cross at the end of a search field with something typed in it, which empties it. The field
 * keeps the focus it has, and takes none: on a phone, no keyboard rises. */
@Component({
  selector: 'app-search-clear',
  template: `
    @if (typed()) {
      <button
        type="button"
        [title]="'Clear the search' | t"
        [attr.aria-label]="'Clear the search' | t"
        (pointerdown)="$event.preventDefault()"
        (mousedown)="$event.preventDefault()"
        (click)="clear()"
      >
        <app-close-mark />
      </button>
    }
  `,
  styles: `
    button {
      position: absolute;
      top: 0;
      right: 0;
      display: grid;
      place-items: center;
      width: 30px;
      height: 100%;
      padding: 0;
      border: 0;
      background: none;
      color: var(--pr-text-2);
      cursor: pointer;
      &:hover {
        color: var(--pr-text);
      }
    }
    :host-context(.phone) button {
      width: 44px;
    }
  `,
  imports: [CloseMark, TPipe],
})
export class SearchClear {
  /** The search field. */
  readonly field = input.required<HTMLInputElement>();
  readonly typed = input.required<string>();

  protected clear() {
    const field = this.field();
    field.value = '';
    field.dispatchEvent(new Event('input', { bubbles: true }));
  }
}

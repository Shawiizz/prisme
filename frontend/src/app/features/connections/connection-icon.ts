import { Component, input } from '@angular/core';
import type { NodeIcon } from '../../core/models/backend';

/** What an icon of the connections can be: those of the nodes and of the menu that adds. */
export type IconName =
  | NodeIcon
  | 'phone'
  | 'headphones'
  | 'booth'
  | 'mic'
  | 'line'
  | 'rec'
  | 'tune'
  | 'plus'
  | 'back'
  | 'close'
  | 'check';

/** The sign of a node, of an item of the menu that adds, or of a key of the screen. */
@Component({
  selector: 'app-connection-icon',
  template: `
    <svg viewBox="0 0 20 20" aria-hidden="true">
      @switch (name()) {
        @case ('prisme') {
          <image href="logo-mark.svg" width="20" height="20" />
        }
        @case ('controller') {
          <rect x="2" y="5" width="16" height="10" rx="1.5" />
          <circle cx="6.5" cy="10" r="2.2" />
          <circle cx="13.5" cy="10" r="2.2" />
        }
        @case ('card') {
          <rect x="2" y="6" width="16" height="8" rx="1.5" />
          <path d="M5 10h2M9 10h2M13 10h2" />
        }
        @case ('computer') {
          <rect x="4" y="4" width="12" height="8" rx="1" />
          <path d="M2 15.5h16" />
        }
        @case ('phone') {
          <rect x="6" y="2.5" width="8" height="15" rx="1.5" />
          <path d="M9 15h2" />
        }
        @case ('record') {
          <circle cx="10" cy="10" r="7" />
          <circle cx="10" cy="10" r="2" />
        }
        @case ('headphones') {
          <path d="M4 12v-1.5a6 6 0 0112 0V12" />
          <rect x="2.5" y="11.5" width="3" height="5.5" rx="1.2" />
          <rect x="14.5" y="11.5" width="3" height="5.5" rx="1.2" />
        }
        @case ('mic') {
          <rect x="7.5" y="2.5" width="5" height="9" rx="2.5" />
          <path d="M4.5 9.5a5.5 5.5 0 0011 0M10 15v3" />
        }
        @case ('line') {
          <path d="M2 10h4M14 10h4" />
          <rect x="6" y="6" width="8" height="8" rx="1.5" />
        }
        @case ('rec') {
          <circle cx="10" cy="10" r="7" />
          <circle cx="10" cy="10" r="3" fill="currentColor" stroke="none" />
        }
        @case ('tune') {
          <path d="M3 6h6M13 6h4M3 14h2M9 14h8" />
          <circle cx="11" cy="6" r="2" />
          <circle cx="7" cy="14" r="2" />
        }
        @case ('booth') {
          <rect x="5" y="2.5" width="10" height="15" rx="1.5" />
          <circle cx="10" cy="12.5" r="2.6" />
          <circle cx="10" cy="6" r="1" />
        }
        @case ('plus') {
          <path d="M10 4v12M4 10h12" />
        }
        @case ('back') {
          <path d="M12 4l-6 6 6 6" />
        }
        @case ('close') {
          <path d="M5 5l10 10M15 5L5 15" />
        }
        @case ('check') {
          <path d="M4 10.5l4 4 8-9" />
        }
      }
    </svg>
  `,
  styles: `
    :host {
      flex: none;
      display: block;
      width: var(--icon, 20px);
      height: var(--icon, 20px);
    }
    svg {
      display: block;
      width: 100%;
      height: 100%;
      fill: none;
      stroke: currentColor;
      stroke-width: 1.4;
      stroke-linecap: round;
      stroke-linejoin: round;
    }
  `,
})
export class ConnectionIcon {
  readonly name = input.required<IconName>();
}

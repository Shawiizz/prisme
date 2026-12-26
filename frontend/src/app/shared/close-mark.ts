import { Component } from '@angular/core';

/** The cross of a key that closes: the same on every window. */
@Component({
  selector: 'app-close-mark',
  template: '<svg viewBox="0 0 16 16" aria-hidden="true"><path d="M4 4l8 8M12 4l-8 8" /></svg>',
  styles: `
    :host {
      display: contents;
    }
    svg {
      display: block;
      width: 16px;
      height: 16px;
      fill: none;
      stroke: currentColor;
      stroke-width: 1.4;
      stroke-linecap: round;
    }
  `,
})
export class CloseMark {}

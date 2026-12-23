import { Component, input, output } from '@angular/core';

/** One of the choices of a setting. */
export interface Choice<T> {
  id: T;
  label: string;
}

/** A setting of the drawer: its name, and what sets it. What goes beside the name, a value or
 * a key, is given as it is; what is as wide as the drawer goes under it. */
@Component({
  selector: 'app-connection-set',
  template: `
    <div class="line">
      <span class="name">{{ name() }}</span>
      <ng-content />
    </div>
    <ng-content select="[below]" />
  `,
  styleUrl: './connection-set.scss',
})
export class ConnectionSet {
  readonly name = input.required<string>();
}

/** A setting that is one choice among a few, as a row of keys the width of the drawer. */
@Component({
  selector: 'app-connection-choice',
  template: `
    <div class="line">
      <span class="name">{{ name() }}</span>
      <ng-content />
    </div>
    <div class="pr-seg pr-seg--lg" role="radiogroup" [attr.aria-label]="name()">
      @for (choice of choices(); track choice.id) {
        <button
          type="button"
          role="radio"
          [attr.aria-checked]="choice.id === value()"
          (click)="chosen.emit(choice.id)"
        >
          {{ choice.label }}
        </button>
      }
    </div>
  `,
  styleUrl: './connection-set.scss',
})
export class ConnectionChoice<T> {
  readonly name = input.required<string>();
  readonly choices = input.required<readonly Choice<T>[]>();
  readonly value = input.required<T>();
  readonly chosen = output<T>();
}

/** A setting that is on or off. */
@Component({
  selector: 'app-connection-switch',
  template: `
    <div class="line">
      <span class="name">{{ name() }}</span>
      <button
        type="button"
        class="pr-switch"
        role="switch"
        [attr.aria-checked]="checked()"
        [attr.aria-label]="name()"
        (click)="toggled.emit(!checked())"
      >
        <span></span>
      </button>
    </div>
  `,
  styleUrl: './connection-set.scss',
})
export class ConnectionSwitch {
  readonly name = input.required<string>();
  readonly checked = input.required<boolean>();
  readonly toggled = output<boolean>();
}

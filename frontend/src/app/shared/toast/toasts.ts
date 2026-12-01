import { Component, effect, inject, untracked } from '@angular/core';
import { EngineService } from '../../core/services/engine.service';
import { ToastService } from '../../core/services/toast.service';
import { PHONE } from '../../core/platform';

/** The toasts of [`ToastService`], at the top of the screen; touched, one goes. The engine's
 * last failure is told as one. */
@Component({
  selector: 'app-toasts',
  template: `
    @for (toast of toasts.shown(); track toast.id) {
      <button
        class="pr-popover toast"
        [class]="toast.kind"
        [attr.role]="toast.kind === 'error' ? 'alert' : 'status'"
        animate.enter="toast-in"
        animate.leave="toast-out"
        (click)="toasts.close(toast.id)"
      >
        {{ toast.text }}
      </button>
    }
  `,
  styles: `
    :host {
      --pr-layer: var(--pr-z-menu);
      position: fixed;
      z-index: var(--pr-layer);
      top: calc(var(--pr-titlebar) + var(--pr-space-2));
      left: 50%;
      translate: -50% 0;
      display: grid;
      justify-items: center;
      gap: var(--pr-space-2);
      width: max-content;
      max-width: min(560px, calc(100vw - 24px));
      pointer-events: none;
    }
    :host(.phone) {
      top: calc(env(safe-area-inset-top) + var(--pr-space-2));
    }
    .toast {
      position: static;
      max-width: 100%;
      padding: var(--pr-space-2) var(--pr-space-4);
      font: 600 var(--pr-size-small) / 1.35 var(--pr-font);
      font-stretch: 100%;
      letter-spacing: normal;
      color: var(--pr-text);
      text-align: center;
      overflow-wrap: anywhere;
      box-shadow: 0 12px 32px rgb(0 0 0 / 0.45);
      pointer-events: auto;
      cursor: pointer;
    }
    // nothing wrong, what was asked not done; something that failed
    .refusal {
      box-shadow:
        inset 3px 0 0 var(--pr-warn),
        0 12px 32px rgb(0 0 0 / 0.45);
    }
    .error {
      border-color: var(--pr-alert);
      box-shadow:
        inset 3px 0 0 var(--pr-alert),
        0 12px 32px rgb(0 0 0 / 0.45);
    }
    // in from above, a touch past its place; out upwards
    .toast-in {
      animation: toast-in 260ms cubic-bezier(0.34, 1.4, 0.64, 1);
    }
    .toast-out {
      animation: toast-out 180ms ease-in forwards;
    }
    @keyframes toast-in {
      from {
        opacity: 0;
        transform: translateY(-16px) scale(0.96);
      }
    }
    @keyframes toast-out {
      to {
        opacity: 0;
        transform: translateY(-10px) scale(0.97);
      }
    }
    @media (prefers-reduced-motion: reduce) {
      .toast-in {
        animation: pr-fade-in 90ms ease-out;
      }
      .toast-out {
        animation: pr-fade-out 120ms ease-in forwards;
      }
    }
  `,
  host: { '[class.phone]': 'PHONE' },
})
export class ToastsView {
  protected readonly PHONE = PHONE;
  protected readonly toasts = inject(ToastService);

  constructor() {
    const engine = inject(EngineService);
    effect(() => {
      const error = engine.error();
      if (error === null) return;
      untracked(() => {
        this.toasts.show(error, 'error');
        engine.error.set(null);
      });
    });
  }
}

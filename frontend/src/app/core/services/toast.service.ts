import { Injectable, signal } from '@angular/core';

/** What a toast says: news (`info`), what was not done though nothing is wrong (`refusal`), or
 * something that failed (`error`). */
export type ToastKind = 'info' | 'refusal' | 'error';

export interface Toast {
  id: number;
  text: string;
  kind: ToastKind;
}

/** How long a toast stays: an error, read to the end, a little longer. */
const SHOWN_MS: Record<ToastKind, number> = { info: 4000, refusal: 4000, error: 7000 };
/** The most toasts shown at once: a new one lets the oldest go. */
const MOST = 3;

/** Short words over the screen that go by themselves after a few seconds, the latest under the
 * others. */
@Injectable({ providedIn: 'root' })
export class ToastService {
  readonly shown = signal<Toast[]>([]);
  private readonly timers = new Map<number, ReturnType<typeof setTimeout>>();
  private made = 0;

  /** Shows `text`, or shows it again for as long if it is shown already. */
  show(text: string, kind: ToastKind = 'info') {
    const same = this.shown().find((t) => t.text === text && t.kind === kind);
    const id = same?.id ?? ++this.made;
    if (!same) {
      const kept = this.shown().slice(-(MOST - 1));
      this.shown()
        .filter((t) => !kept.includes(t))
        .forEach((t) => this.close(t.id));
      this.shown.set([...kept, { id, text, kind }]);
    }
    clearTimeout(this.timers.get(id));
    this.timers.set(
      id,
      setTimeout(() => this.close(id), SHOWN_MS[kind]),
    );
  }

  close(id: number) {
    clearTimeout(this.timers.get(id));
    this.timers.delete(id);
    this.shown.update((shown) => shown.filter((t) => t.id !== id));
  }
}

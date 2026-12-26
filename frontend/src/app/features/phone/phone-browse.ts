import { DestroyRef, Injectable, inject, signal } from '@angular/core';

/** How long the list stays up once nothing is done in it (ms). */
export const IDLE_MS = 6000;

/**
 * Whether the phone shows the tracks of the library: they come up when a controller's knob
 * browses them, and go once nothing has been done in them for a while (what holds them open,
 * a menu of a track, keeps them). Brought up by hand, they stay until they are sent away.
 */
@Injectable()
export class PhoneBrowse {
  private readonly up = signal(false);
  readonly open = this.up.asReadonly();
  private timer: ReturnType<typeof setTimeout> | undefined;
  private holds = 0;
  private byHand = false;

  constructor() {
    inject(DestroyRef).onDestroy(() => clearTimeout(this.timer));
  }

  /** The list is up, for a while longer, or for good if `byHand`. */
  show(byHand = false) {
    this.byHand ||= byHand;
    this.up.set(true);
    this.keep();
  }

  hide() {
    clearTimeout(this.timer);
    this.byHand = false;
    this.up.set(false);
  }

  toggle(byHand = false) {
    if (this.up()) this.hide();
    else this.show(byHand);
  }

  /** Something was done in the list: its time starts anew. */
  keep() {
    clearTimeout(this.timer);
    if (this.up()) this.timer = setTimeout(() => this.idle(), IDLE_MS);
  }

  /** The list stays up until the function returned is called. */
  hold(): () => void {
    this.holds++;
    return () => {
      this.holds--;
      this.keep();
    };
  }

  private idle() {
    if (this.holds === 0 && !this.byHand) this.up.set(false);
  }
}

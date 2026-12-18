import { Injectable, signal } from '@angular/core';

/** A deck's menu asked for from another part of the screen: the deck, where, and a count so
 * that the same ask twice is told twice. */
export interface MenuAsk {
  deck: number;
  x: number;
  y: number;
  count: number;
}

@Injectable({ providedIn: 'root' })
export class DeckMenuService {
  readonly asked = signal<MenuAsk | null>(null);
  private count = 0;

  open(deck: number, event: MouseEvent) {
    this.asked.set({ deck, x: event.clientX, y: event.clientY, count: ++this.count });
  }
}

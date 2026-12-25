import { Injectable, signal } from '@angular/core';
import type { PadPage } from '../models/backend';

/** What a deck's pads do on the screen: hot cues and sounds, or the pads of a backend mode. */
export type PadMode = 'cues' | PadPage | 'sampler';

interface Shown {
  mode: PadMode;
  page: number;
}

const FIRST: Shown = { mode: 'cues', page: 0 };
/** Where the effects of a controller's PAD FX 2 key start, after the two pages of PAD FX 1. */
const SECOND_BANK = 2;

/** The mode and the page of each deck's pads on the screen, kept while the screen is away. */
@Injectable({ providedIn: 'root' })
export class DeckPadsStateService {
  private readonly shown = signal<Readonly<Record<number, Shown>>>({});

  mode(deck: number): PadMode {
    return this.of(deck).mode;
  }

  page(deck: number): number {
    return this.of(deck).page;
  }

  /** The pads of `deck` in `mode`, on their first page; `fx2` for the second bank of effects. */
  choose(deck: number, mode: PadMode | 'fx2') {
    this.set(deck, mode === 'fx2' ? { mode: 'fx', page: SECOND_BANK } : { mode, page: 0 });
  }

  turn(deck: number, page: number) {
    this.set(deck, { ...this.of(deck), page });
  }

  private of(deck: number): Shown {
    return this.shown()[deck] ?? FIRST;
  }

  private set(deck: number, shown: Shown) {
    this.shown.update((all) => ({ ...all, [deck]: shown }));
  }
}

import { Injectable, computed, effect, signal } from '@angular/core';
import { saveSize, savedSize } from '../../shared/resize';

/** What the DJ may take off the main screen to leave its room to the rest. */
export const VIEW_PARTS = ['overviews', 'stems', 'pads', 'loops', 'mixer', 'eq', 'side'] as const;
export type ViewPart = (typeof VIEW_PARTS)[number];

const KEY = 'prisme.view';

const everything = (): Record<ViewPart, boolean> =>
  Object.fromEntries(VIEW_PARTS.map((part) => [part, true])) as Record<ViewPart, boolean>;

/** Which parts of the main screen are shown, kept from one start to the next; all of them at
 * first. */
@Injectable({ providedIn: 'root' })
export class ViewService {
  private readonly shown = signal(this.saved());
  /** Each deck's whole track, above A's zoom and under B's. */
  readonly overviews = computed(() => this.shown().overviews);
  /** The band of each deck with the lanes of its stems and its mute keys. */
  readonly stems = computed(() => this.shown().stems);
  /** The pad rows of each deck, with the rail of their modes. */
  readonly pads = computed(() => this.shown().pads);
  /** The loop's size, halves and keys beside each platter. */
  readonly loops = computed(() => this.shown().loops);
  /** The mixer's column between the decks. */
  readonly mixer = computed(() => this.shown().mixer);
  /** The knobs of each channel's trim and EQ. */
  readonly eq = computed(() => this.shown().eq);
  /** The crates, history and folders at the left of the library. */
  readonly side = computed(() => this.shown().side);
  /** Nothing was taken off. */
  readonly whole = computed(() => VIEW_PARTS.every((part) => this.shown()[part]));

  constructor() {
    effect(() => saveSize(KEY, this.shown()));
  }

  has(part: ViewPart): boolean {
    return this.shown()[part];
  }

  toggle(part: ViewPart) {
    this.shown.update((shown) => ({ ...shown, [part]: !shown[part] }));
  }

  /** Every part shown again. */
  reset() {
    this.shown.set(everything());
  }

  private saved(): Record<ViewPart, boolean> {
    const kept = savedSize<Partial<Record<ViewPart, unknown>>>(KEY);
    const all = everything();
    for (const part of VIEW_PARTS) all[part] = kept?.[part] !== false;
    return all;
  }
}

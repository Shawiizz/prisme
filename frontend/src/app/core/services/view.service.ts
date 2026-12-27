import { Injectable, computed, effect, signal } from '@angular/core';
import { saveSize, savedSize } from '../../shared/resize';

/** What the DJ may take off the main screen to leave its room to the rest. */
const VIEW_PARTS = ['overviews', 'stems', 'pads', 'loops', 'mixer', 'eq', 'side'] as const;
export type ViewPart = (typeof VIEW_PARTS)[number];

const KEY = 'prisme.view';
const WAVES_KEY = 'prisme.view.waves';

const everything = (): Record<ViewPart, boolean> =>
  Object.fromEntries(VIEW_PARTS.map((part) => [part, true])) as Record<ViewPart, boolean>;

/** Which parts of the main screen are shown, kept from one start to the next; all of them at
 * first. */
@Injectable({ providedIn: 'root' })
export class ViewService {
  private readonly shown = signal(this.saved());
  /** Each deck's whole track. */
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
  /** The height of a deck's wave as last resized (px), by how many decks there are; without one,
   * the window sets it. */
  private readonly waves = signal<Partial<Record<number, number>>>(savedSize(WAVES_KEY) ?? {});
  /** Nothing was taken off nor resized. */
  readonly whole = computed(
    () => VIEW_PARTS.every((part) => this.shown()[part]) && Object.keys(this.waves()).length === 0,
  );

  constructor() {
    effect(() => saveSize(KEY, this.shown()));
    effect(() => saveSize(WAVES_KEY, this.waves()));
  }

  has(part: ViewPart): boolean {
    return this.shown()[part];
  }

  toggle(part: ViewPart) {
    this.shown.update((shown) => ({ ...shown, [part]: !shown[part] }));
  }

  waveHeight(decks: number): number | null {
    return this.waves()[decks] ?? null;
  }

  /** The wave of each of `decks` decks `height` px high, or as the window sets it. */
  resizeWaves(decks: number, height: number | null) {
    this.waves.update(({ [decks]: _, ...others }) =>
      height === null ? others : { ...others, [decks]: height },
    );
  }

  /** Every part shown again, at the size it has by itself. */
  reset() {
    this.shown.set(everything());
    this.waves.set({});
  }

  private saved(): Record<ViewPart, boolean> {
    const kept = savedSize<Partial<Record<ViewPart, unknown>>>(KEY);
    const all = everything();
    for (const part of VIEW_PARTS) all[part] = kept?.[part] !== false;
    return all;
  }
}

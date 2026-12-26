import { Injectable, computed, effect, inject, signal, untracked } from '@angular/core';
import { EngineService } from './engine.service';

/** The decks one layer shows. */
export const PER_LAYER = 2;

/**
 * Which decks the screen shows the controls of: two at a time, so that a window and a controller
 * read alike.
 * With two decks, always both; with four, the layer chosen (A and B, or C and D), which follows
 * a track loaded on a deck of the other one.
 */
@Injectable({ providedIn: 'root' })
export class LayerService {
  private readonly engine = inject(EngineService);
  private readonly chosen = signal(0);
  private loaded: (string | undefined)[] = [];

  /** The decks in use, whatever the layer. */
  readonly all = this.engine.deckIndexes;
  /** How many layers the decks in use make. */
  readonly count = computed(() => Math.ceil(this.engine.deckIndexes().length / PER_LAYER));
  readonly layer = computed(() => Math.min(this.chosen(), this.count() - 1));
  /** The decks of the layer shown, left to right. */
  readonly decks = computed(() =>
    this.engine.deckIndexes().slice(this.layer() * PER_LAYER, (this.layer() + 1) * PER_LAYER),
  );

  constructor() {
    effect(() => {
      const paths = this.engine.tracks().map((track) => track?.path);
      untracked(() => {
        const changed = paths.findIndex((path, deck) => path && path !== this.loaded[deck]);
        this.loaded = paths;
        if (changed >= 0) this.show(changed);
      });
    });
  }

  choose(layer: number) {
    this.chosen.set(layer);
  }

  /** The layer `deck` is in. */
  show(deck: number) {
    this.choose(Math.floor(deck / PER_LAYER));
  }
}

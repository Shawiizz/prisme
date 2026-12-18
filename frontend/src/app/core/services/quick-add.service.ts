import { Injectable, computed, inject, signal } from '@angular/core';
import { EngineService } from './engine.service';
import { attempt } from '../errors';
import type { QuickAdd, QuickAdded, QuickPick, TrackSource } from '../models/backend';

/**
 * The pop-up that adds tracks to the list shown (`NavigationService.quickAdd`): the backend
 * browses the library for it on its own, the list shown behind it left as it is, and tells
 * what the pop-up shows after each gesture (the list, its search, the tracks picked, a window
 * of rows).
 */
@Injectable({ providedIn: 'root' })
export class QuickAddService {
  private readonly engine = inject(EngineService);

  readonly view = signal<QuickAdd | null>(null);
  readonly error = signal<string | null>(null);
  /** How many tracks the last add put in the list; `null` until one does, and once the pop-up
   * shows another list or picks. */
  readonly added = signal<number | null>(null);
  readonly rows = computed(() => this.view()?.rows ?? []);
  readonly count = computed(() => this.view()?.count ?? 0);
  readonly picked = computed(() => this.view()?.picked ?? 0);

  open() {
    this.added.set(null);
    return this.tell('quick_add_open');
  }

  show(source: TrackSource) {
    this.added.set(null);
    return this.tell('quick_add_show', { source });
  }

  search(text: string) {
    this.added.set(null);
    return this.tell('quick_add_search', { text });
  }

  pick(at: number, how: QuickPick) {
    this.added.set(null);
    return this.tell('quick_add_pick', { at, how });
  }

  pickAll() {
    this.added.set(null);
    return this.tell('quick_add_pick_all');
  }

  clear() {
    this.added.set(null);
    return this.tell('quick_add_clear');
  }

  /** The pop-up shows `count` rows from the `first`. */
  window(first: number, count: number) {
    return this.tell('quick_add_window', { first, count });
  }

  /** Puts the row `at` (`null`: the tracks picked) at the end of the list. */
  add(at: number | null) {
    return attempt(this.error, async () => {
      const done = await this.engine.ordered<QuickAdded>('quick_add_add', { at });
      this.view.set(done.quickAdd);
      this.added.set(done.added);
    });
  }

  private tell(command: string, args: Record<string, unknown> = {}) {
    return attempt(this.error, async () =>
      this.view.set(await this.engine.ordered<QuickAdd>(command, args)),
    );
  }
}

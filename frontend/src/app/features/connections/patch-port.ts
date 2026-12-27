import { Component, computed, inject, input } from '@angular/core';
import { EngineService } from '../../core/services/engine.service';
import { PatchBoard } from './patch-board';
import { SIGNALS } from './signals';
import type { PortView } from './patch';

/** A port of a node: the dot a cable is on, taken by it, and its name beside it, which opens the
 * settings of what it is of; for a deck on a record, how its signal is. */
@Component({
  selector: 'app-patch-port',
  templateUrl: './patch-port.html',
  styleUrl: './patch-port.scss',
  host: {
    '[class]': 'look()',
    '[attr.data-row]': 'port().id',
    '[attr.title]': 'port().about',
    '[class.is-target]': 'board.targets().has(port().id)',
    '[class.is-over]': 'board.over() === port().id',
    '[class.is-anchor]': 'anchor()',
    '[class.is-out]': 'out()',
  },
})
export class PatchPort {
  readonly port = input.required<PortView>();

  protected readonly board = inject(PatchBoard);
  private readonly engine = inject(EngineService);

  protected readonly look = computed(() => {
    const { flow, state, kind } = this.port();
    return `is-${flow} is-${state}${kind ? ` kind-${kind}` : ''}`;
  });
  /** The cable in hand is on it. */
  protected readonly anchor = computed(() => this.board.anchor() === this.port().id);
  /** The cable in hand cannot go to it. */
  protected readonly out = computed(
    () => this.board.holding() && !this.anchor() && !this.board.targets().has(this.port().id),
  );
  /** The signal of the record that comes into a deck, while it has one or waits for it. */
  protected readonly signal = computed(() => {
    const { deck, flow, state } = this.port();
    if (deck === null || flow === 'source' || state !== 'linked') return null;
    const signal = this.engine.deckStatus(deck)?.vinyl.signal ?? 'none';
    const waited = this.engine.decks().at(deck)?.vinylEnabled ?? false;
    return signal !== 'none' || waited ? SIGNALS[signal] : null;
  });

  protected key(event: Event, act: 'press' | 'erase') {
    event.preventDefault();
    this.board[act](this.port().id);
  }
}

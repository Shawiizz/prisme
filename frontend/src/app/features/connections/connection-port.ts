import { Component, computed, inject, input } from '@angular/core';
import { EngineService } from '../../core/services/engine.service';
import { deckLetter } from '../../shared/time';
import { ConnectionMeter } from './connection-meter';
import { ConnectionsBoard } from './connections-board';
import { PortView, SIGNALS } from './connections-model';

/**
 * A row of a node holding a port: its dot, on the node's edge, where a cable is pulled from or
 * dropped; what it is called, what plays or takes there, and its level. A deck's name opens its
 * settings, the signal of its record beside it, and so does that of a live source. The dot is a key: Enter holds its cable, Enter on
 * another port the cable can go to puts it there, Delete cuts it.
 */
@Component({
  selector: 'app-connection-port',
  imports: [ConnectionMeter],
  templateUrl: './connection-port.html',
  styleUrl: './connection-port.scss',
  host: {
    '[attr.data-port]': 'port().id',
    '[class]': 'wire()',
    '[class.is-right]': "port().side === 'right'",
    '[class.is-end]': 'alignEnd()',
    '[class.is-lane]': 'lane()',
    '[class.is-linked]': "port().state !== 'free'",
    '[class.is-broken]': "port().state === 'broken'",
    '[class.is-target]': 'targeted()',
    '[class.is-hover]': 'hovered()',
    '[class.is-lifted]': 'lifted()',
  },
})
export class ConnectionPort {
  readonly port = input.required<PortView>();
  /** The label is set against the dot, not the other edge of the row. */
  readonly alignEnd = input(false);
  /** A line runs from the dot into the node. */
  readonly lane = input(false);
  /** Its name is at the other end of its line. */
  readonly unnamed = input(false);

  protected readonly board = inject(ConnectionsBoard);
  private readonly engine = inject(EngineService);

  protected readonly targeted = computed(() => this.board.targets().has(this.port().id));
  protected readonly hovered = computed(() => this.board.hover() === this.port().id);
  protected readonly lifted = computed(() => this.board.lifted() === this.port().id);
  protected readonly armed = computed(() => this.board.armed() === this.port().id);
  /** The deck this port brings something into. */
  protected readonly deck = computed(() => {
    const { flow, deck } = this.port();
    return flow === 'sink' ? deck : null;
  });
  protected readonly letter = computed(() => deckLetter(this.deck() ?? 0));
  /** While a cable is held from the keyboard, the keys go to the ports it can go to. */
  protected readonly tabbable = computed(
    () => this.board.armed() === null || this.armed() || this.targeted(),
  );
  protected readonly wire = computed(() => {
    const { state, kind, carries } = this.port();
    const carried = kind ?? carries;
    return state !== 'free' && carried ? `kind-${carried}` : '';
  });

  /** The signal of the record that comes into the deck: none is told only of a deck that waits
   * for it. */
  protected readonly record = computed(() => {
    const deck = this.deck();
    if (deck === null || this.port().state !== 'linked') return null;
    const signal = this.engine.deckStatus(deck)?.vinyl.signal ?? 'none';
    const waited = this.engine.decks().at(deck)?.vinylEnabled ?? false;
    return signal !== 'none' || waited ? SIGNALS[signal] : null;
  });

  protected pressed(event: PointerEvent) {
    this.board.press(this.port(), event);
  }

  protected keyed(event: Event, act: 'activate' | 'cut') {
    event.preventDefault();
    this.board[act](this.port());
  }

  protected open() {
    const deck = this.deck();
    const { live } = this.port();
    if (deck !== null) this.board.open({ kind: 'deck', deck });
    else if (live) this.board.open({ kind: 'live', source: live });
  }
}

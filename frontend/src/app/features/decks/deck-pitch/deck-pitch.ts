import { Component, computed, inject, input } from '@angular/core';
import { deckTempo } from '../../../core/deck-tempo';
import { TPipe } from '../../../core/i18n/t.pipe';
import { DeckKeysService } from '../../../core/services/deck-keys.service';
import { AssignTarget, deckAction } from '../../../shared/assign/assign';
import { Fader } from '../../../shared/fader/fader';

/**
 * A deck's tempo fader, beside its platter, where a turntable has it and the same way up:
 * faster is down. Held by a record or by sync, it only shows the rate played and, on a record,
 * where to bring the turntable's own fader to match the other deck. While the fader of its
 * controller has yet to be brought to the tempo, it shows where that one stands and which way to
 * move it.
 */
@Component({
  selector: 'app-deck-pitch',
  templateUrl: './deck-pitch.html',
  styleUrl: './deck-pitch.scss',
  imports: [Fader, TPipe, AssignTarget],
})
export class DeckPitch {
  readonly deck = input.required<number>();

  protected readonly keys = inject(DeckKeysService);
  private readonly tempo = deckTempo(this.deck);
  protected readonly held = this.tempo.held;
  protected readonly targetAt = this.tempo.targetAt;
  protected readonly apartAt = this.tempo.apartAt;
  protected readonly apartAbove = computed(() => (this.apartAt() ?? 0) < this.tempo.position());
  /** The fader's top is its highest value: the position goes in upside down. */
  protected readonly value = computed(() => 1 - this.tempo.position());

  protected action(name: string): string {
    return deckAction(this.deck(), name);
  }
}

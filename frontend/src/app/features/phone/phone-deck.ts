import { Component, booleanAttribute, computed, inject, input } from '@angular/core';
import { deckReadouts } from '../../core/deck-readouts';
import { deckTempo } from '../../core/deck-tempo';
import { t } from '../../core/i18n/i18n';
import { TPipe } from '../../core/i18n/t.pipe';
import { EngineService } from '../../core/services/engine.service';
import { Cover } from '../../shared/cover/cover';
import { KeyChip } from '../../shared/key-chip/key-chip';
import { deckLetter } from '../../shared/time';
import { formatLeft, formatWhole } from './phone-time';

/**
 * A deck's figures, read from a step away: its letter lit while it plays, its track, the time
 * left in large figures with the time played under it, its tempo and its key, and what it
 * holds of the sync (a lock, the lead). It takes no touch: the DJ plays on a controller.
 * `right` mirrors it, for the deck on the right; `compact` leaves a line (letter, track, time
 * left).
 */
@Component({
  selector: 'app-phone-deck',
  templateUrl: './phone-deck.html',
  styleUrl: './phone-deck.scss',
  host: {
    role: 'group',
    '[attr.aria-label]': 'label()',
    '[class.right]': 'right()',
    '[class.compact]': 'compact()',
  },
  imports: [Cover, KeyChip, TPipe],
})
export class PhoneDeck {
  readonly deck = input.required<number>();
  readonly right = input(false, { transform: booleanAttribute });
  readonly compact = input(false, { transform: booleanAttribute });

  private readonly engine = inject(EngineService);
  private readonly readouts = deckReadouts(this.deck);
  private readonly tempo = deckTempo(this.deck);
  protected readonly letter = computed(() => deckLetter(this.deck()));
  protected readonly label = computed(() => t('Deck {deck}', { deck: this.letter() }));
  protected readonly loading = computed(() => this.engine.loading()[this.deck()]);
  protected readonly track = this.readouts.track;
  protected readonly bpm = this.readouts.bpm;
  protected readonly key = this.readouts.key;
  protected readonly ending = this.readouts.ending;
  protected readonly playing = computed(() => this.readouts.status()?.playing ?? false);
  protected readonly locked = computed(() => this.tempo.syncState() === 'locked');
  protected readonly matched = computed(() => this.tempo.syncState() === 'matched');
  protected readonly leader = computed(() => this.readouts.status()?.sync.leader ?? false);
  protected readonly left = computed(() => {
    const seconds = this.readouts.status()?.remainingS ?? null;
    return seconds === null ? '—' : formatLeft(seconds);
  });
  protected readonly played = computed(() => formatWhole(this.readouts.status()?.positionS ?? 0));
}

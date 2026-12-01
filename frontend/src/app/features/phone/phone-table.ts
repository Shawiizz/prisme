import { NgTemplateOutlet } from '@angular/common';
import { Component, computed, inject, linkedSignal, output, signal } from '@angular/core';
import { closedByBack } from '../../core/back';
import { landscape } from '../../core/orientation';
import { EngineService } from '../../core/services/engine.service';
import { FxService } from '../../core/services/fx.service';
import { MixerService } from '../../core/services/mixer.service';
import { TPipe } from '../../core/i18n/t.pipe';
import { Fader } from '../../shared/fader/fader';
import { deckLetter } from '../../shared/time';
import { DeckControls } from '../deck/deck-controls/deck-controls';
import { PhaseStrip } from '../deck/phase-strip/phase-strip';
import { PhoneChannel } from './phone-channel';
import { PhoneDeck } from './phone-deck';
import { PhoneMixer } from './phone-mixer';
import { PhonePads } from './phone-pads';
import { PhonePitch } from './phone-pitch';
import { PhoneStems } from './phone-stems';
import { inSight } from './phone-sight';

type Side = 'a' | 'b';
type Floating = { kind: 'pads' | 'pitch' | 'stems'; side: Side };

/** The deck of a side: its first, until another of that side is chosen (while it is there). */
function sideDeck(decks: () => number[]) {
  return linkedSignal<number[], number>({
    source: decks,
    computation: (all, previous) =>
      previous && all.includes(previous.value) ? previous.value : all[0],
  });
}

/**
 * A phone or a tablet nothing is plugged into, played as a table: the waveforms of both sides,
 * a channel each, the crossfader, and under each thumb the keys of its deck. Its pads and its
 * pitch and its stems float over the table when asked for. Wider than tall, the pads and the
 * keys of each deck go down its side of the screen.
 */
@Component({
  selector: 'app-phone-table',
  templateUrl: './phone-table.html',
  styleUrl: './phone-table.scss',
  imports: [
    DeckControls,
    Fader,
    NgTemplateOutlet,
    PhaseStrip,
    PhoneChannel,
    PhoneDeck,
    PhoneMixer,
    PhonePads,
    PhonePitch,
    PhoneStems,
    TPipe,
  ],
})
export class PhoneTable {
  /** The settings of a deck are asked for. */
  readonly opened = output<number>();

  protected readonly mixer = inject(MixerService);
  private readonly engine = inject(EngineService);
  protected readonly wide = landscape();
  /** The decks on each side of the crossfader, as the backend sets them; those it leaves out
   * of the crossfader on the left. */
  protected readonly lefts = computed(() =>
    this.engine.deckIndexes().filter((d) => this.engine.decks()[d].side !== 'right'),
  );
  protected readonly rights = computed(() =>
    this.engine.deckIndexes().filter((d) => this.engine.decks()[d].side === 'right'),
  );
  protected readonly left = sideDeck(this.lefts);
  protected readonly right = sideDeck(this.rights);
  /** Upright with four decks: the ends of the crossfader choose the deck of each side. */
  protected readonly choosing = computed(() => !this.wide() && this.lefts().length > 1);
  protected readonly letter = deckLetter;
  /** The sheet of the mixer is open. */
  protected readonly mixing = signal(false);
  /** The sheet of the unit of effects is open. */
  protected readonly unit = signal(false);
  protected readonly fx = inject(FxService);
  /** What floats over the table. Held sideways, the pads are down the sides already and the
   * pitch has no key: only the stems stay open. */
  protected readonly floating = linkedSignal<boolean, Floating | null>({
    source: this.wide,
    computation: (wide, previous) => {
      const open = previous?.value ?? null;
      return wide && open?.kind !== 'stems' ? null : open;
    },
  });
  protected readonly floatingDeck = computed(() => {
    const floating = this.floating();
    return floating && this.deckOf(floating.side);
  });

  constructor() {
    closedByBack(
      () => this.floating() !== null,
      () => this.floating.set(null),
    );
    inSight(() => (this.mixer.internal() ? { kind: 'crossfader' } : null));
  }

  protected deckOf(side: Side): number {
    return side === 'a' ? this.left() : this.right();
  }

  protected decksOf(side: Side): number[] {
    return side === 'a' ? this.lefts() : this.rights();
  }

  protected choose(side: Side, deck: number) {
    (side === 'a' ? this.left : this.right).set(deck);
  }

  /** Opens what floats, or closes it when it is the one open. */
  protected toggle(kind: Floating['kind'], side: Side) {
    const open = this.floating();
    this.floating.set(open?.kind === kind && open.side === side ? null : { kind, side });
  }

  protected isOpen(kind: Floating['kind'], side: Side): boolean {
    const open = this.floating();
    return open?.kind === kind && open.side === side;
  }
}

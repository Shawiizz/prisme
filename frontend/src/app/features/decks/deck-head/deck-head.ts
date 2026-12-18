import { Component, computed, inject, input, signal, viewChild } from '@angular/core';
import { deckReadouts } from '../../../core/deck-readouts';
import { deckTempo } from '../../../core/deck-tempo';
import { t } from '../../../core/i18n/i18n';
import { TPipe } from '../../../core/i18n/t.pipe';
import { EngineService } from '../../../core/services/engine.service';
import { AssignTarget, deckAction } from '../../../shared/assign/assign';
import { Cover } from '../../../shared/cover/cover';
import { KeyChip } from '../../../shared/key-chip/key-chip';
import { musicalKeyName } from '../../../shared/musical-key';
import { Press } from '../../../shared/press';
import { deckLetter, formatTime } from '../../../shared/time';
import { DeckDrop } from '../../deck/deck-drop/deck-drop';
import { DeckDropTarget } from '../../deck/deck-drop/deck-drop-target';
import { DeckMenu } from '../../deck/deck-menu/deck-menu';
import { GridEditor } from '../../deck/grid-editor/grid-editor';

/**
 * The first band of a deck, who it is: its letter, cover, title, artist, tempo and key (which
 * open the grid and key editor), the time left and elapsed, and its keys of sync and key. A
 * right click on it opens the deck's menu; a track dragged onto it is loaded.
 */
@Component({
  selector: 'app-deck-head',
  templateUrl: './deck-head.html',
  styleUrl: './deck-head.scss',
  host: {
    role: 'group',
    '[attr.aria-label]': 'label()',
    '(contextmenu)': 'menu().openAt($event)',
  },
  hostDirectives: [{ directive: DeckDropTarget, inputs: ['appDeckDropTarget: deck'] }],
  imports: [AssignTarget, Cover, DeckDrop, DeckMenu, GridEditor, KeyChip, Press, TPipe],
})
export class DeckHead {
  readonly deck = input.required<number>();

  protected readonly engine = inject(EngineService);
  protected readonly menu = viewChild.required(DeckMenu);
  private readonly readouts = deckReadouts(this.deck);
  private readonly tempo = deckTempo(this.deck);
  protected readonly track = this.readouts.track;
  protected readonly status = this.readouts.status;
  protected readonly remaining = this.readouts.remaining;
  protected readonly ending = this.readouts.ending;
  protected readonly bpm = this.readouts.bpm;
  protected readonly key = this.readouts.key;
  protected readonly syncState = this.tempo.syncState;
  protected readonly keyName = musicalKeyName;
  protected readonly letter = computed(() => deckLetter(this.deck()));
  protected readonly label = computed(() => t('Deck {deck}', { deck: this.letter() }));
  protected readonly loading = computed(() => this.engine.loading()[this.deck()]);
  protected readonly editing = signal(false);

  protected readonly elapsed = computed(() => formatTime(this.status()?.positionS ?? 0));
  protected readonly keyShifted = computed(
    () => this.key()?.camelot !== this.track()?.key?.camelot,
  );
  protected readonly shift = computed(() => {
    const semitones = this.track()?.keyShift ?? 0;
    return `${semitones > 0 ? '+' : semitones < 0 ? '−' : '±'}${Math.abs(semitones)}`;
  });
  protected readonly leader = computed(() => this.status()?.sync.leader ?? false);
  protected readonly canSyncKey = computed(() => this.status()?.canSyncKey ?? false);
  private readonly syncKey = computed(() => this.status()?.sync.key ?? 'noGrid');
  protected readonly canSync = computed(
    () => this.syncKey() === 'lock' || this.syncKey() === 'once',
  );
  protected readonly syncTitle = computed(() => {
    switch (this.syncKey()) {
      case 'absolute':
        return t('Sync needs relative mode or internal play');
      case 'noGrid':
        return t('No beat grid');
      case 'once':
        return t('Match the tempo and beats once');
      case 'lock':
        return t('Tap: lock to the leader · hold: match its tempo and beats once');
    }
  });

  protected action(name: string): string {
    return deckAction(this.deck(), name);
  }
}

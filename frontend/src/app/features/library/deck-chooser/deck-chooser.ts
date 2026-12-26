import {
  Component,
  ElementRef,
  afterNextRender,
  computed,
  inject,
  signal,
  viewChild,
} from '@angular/core';
import { likelyDeck } from '../../../core/deck-choice';
import { TPipe } from '../../../core/i18n/t.pipe';
import { EngineService } from '../../../core/services/engine.service';
import { LibraryService } from '../../../core/services/library.service';
import { NavigationService } from '../../../core/services/navigation.service';
import { Cover } from '../../../shared/cover/cover';
import { Dismiss, overlay } from '../../../shared/overlay';
import { deckLetter } from '../../../shared/time';
import { CloseMark } from '../../../shared/close-mark';

/**
 * Which deck the track double-clicked goes on, when more than one could take it: a tile per
 * deck with what it holds, a deck that plays marked with a "!". The stopped deck first is
 * chosen; the arrow keys move, Enter or a click loads there, a letter loads on its deck.
 */
@Component({
  selector: 'app-deck-chooser',
  templateUrl: './deck-chooser.html',
  styleUrl: './deck-chooser.scss',
  imports: [CloseMark, TPipe, Dismiss, Cover],
})
export class DeckChooser {
  protected readonly holds = inject(EngineService).holds;
  private readonly library = inject(LibraryService);
  private readonly navigation = inject(NavigationService);

  private readonly list = viewChild.required<ElementRef<HTMLElement>>('list');
  /** The deck the keys are on. */
  protected readonly active = signal(likelyDeck(this.holds()));
  protected readonly letter = deckLetter;

  private readonly decks = computed(() => this.holds().map((hold) => hold.deck));

  constructor() {
    overlay(
      () => true,
      () => this.close(),
    );
    afterNextRender(() => this.list().nativeElement.focus());
  }

  protected key(event: KeyboardEvent) {
    if (event.ctrlKey || event.altKey || event.metaKey) return;
    const moves: Record<string, number> = { ArrowLeft: -1, ArrowRight: 1 };
    const rows = this.columns();
    moves['ArrowUp'] = -rows;
    moves['ArrowDown'] = rows;
    if (event.key in moves) {
      event.preventDefault();
      this.move(moves[event.key]);
    } else if (event.key === 'Enter') {
      event.preventDefault();
      this.load(this.active());
    } else if (/^[a-d]$/i.test(event.key)) {
      const deck = event.key.toLowerCase().charCodeAt(0) - 97;
      if (this.decks().includes(deck)) {
        event.preventDefault();
        this.load(deck);
      }
    }
  }

  /** Loads the track on `deck`, which the DJ chose knowing what it holds. */
  protected load(deck: number) {
    const asked = this.navigation.deckChoice();
    this.close();
    if (asked) void this.library.load(asked.path, deck, asked.playedAtMs, true);
  }

  protected close() {
    this.navigation.deckChoice.set(null);
  }

  private columns(): number {
    const style = getComputedStyle(this.list().nativeElement).gridTemplateColumns;
    return Math.max(1, style.split(' ').filter(Boolean).length);
  }

  private move(steps: number) {
    const decks = this.decks();
    const at = decks.indexOf(this.active()) + steps;
    if (at >= 0 && at < decks.length) this.active.set(decks[at]);
  }
}

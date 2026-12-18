import { Component, booleanAttribute, computed, inject, input } from '@angular/core';
import { landscape } from '../../core/orientation';
import { LayerService } from '../../core/services/layer.service';
import { TPipe } from '../../core/i18n/t.pipe';
import { DeckWaveform } from '../deck/deck-waveform/deck-waveform';
import { SettingMoved } from '../../shared/setting-moved/setting-moved';
import { deckLetter } from '../../shared/time';
import { PhoneBrowse } from './phone-browse';
import { PhoneDeck } from './phone-deck';
import { PhoneLibrary } from './phone-library';

/** A finger moving the handle this far (px) pulls the list, less is a touch. */
const PULL_PX = 24;

/**
 * The decks on a phone, read from a step away and not touched: the figures of each deck on
 * its side, the whole tracks and the two scrolling views between them, as on the computer.
 * The tracks the controller's knob goes through come up over the waves (the whole tracks stay
 * above them) and go once it rests; upright, they are under the figures for good, and the
 * handle pulls them up, the figures leaving a line each.
 */
@Component({
  selector: 'app-phone-decks',
  templateUrl: './phone-decks.html',
  styleUrl: './phone-decks.scss',
  host: { '[class.browsing]': 'browse.open()' },
  imports: [DeckWaveform, PhoneDeck, PhoneLibrary, SettingMoved, TPipe],
})
export class PhoneDecks {
  /** A sheet covers the screen: it shows the library, which the list leaves to it. */
  readonly covered = input(false, { transform: booleanAttribute });

  protected readonly browse = inject(PhoneBrowse);
  private readonly layer = inject(LayerService);
  protected readonly wide = landscape();
  /** The two decks shown, `null` before the backend tells them. */
  protected readonly pair = computed(() => {
    const [first, second] = this.layer.decks();
    return first === undefined || second === undefined ? null : { first, second };
  });
  protected readonly listUp = computed(
    () => !this.covered() && (this.browse.open() || !this.wide()),
  );
  protected readonly letter = deckLetter;
  private pressedAt = 0;
  private pulled = false;

  protected press(event: PointerEvent) {
    this.pressedAt = event.clientY;
    this.pulled = false;
  }

  /** The handle pulled up brings the list up, pulled down sends it away. */
  protected release(event: PointerEvent) {
    const moved = event.clientY - this.pressedAt;
    this.pulled = Math.abs(moved) > PULL_PX;
    if (this.pulled) {
      if (moved < 0) this.browse.show();
      else this.browse.hide();
    }
  }

  /** Touched, or pressed with a key, the handle takes the list up or away as it is. */
  protected touch() {
    if (!this.pulled) this.browse.toggle();
    this.pulled = false;
  }
}

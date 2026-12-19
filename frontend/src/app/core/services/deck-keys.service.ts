import { Injectable, inject } from '@angular/core';
import { EngineService } from './engine.service';
import type { StemPart } from '../models/backend';

/** What the keys of a deck's console do beyond a plain press: its stems, its loops, its tempo, slip
 * and quantize. */
@Injectable({ providedIn: 'root' })
export class DeckKeysService {
  private readonly engine = inject(EngineService);

  /** Mutes or plays a part of the track on `deck` (until the next load), on the next bar with
   * quantize. */
  toggleStem(deck: number, part: StemPart) {
    return this.engine.press(deck, part);
  }

  /** A loop of the deck's size where it plays, or out of it. */
  autoLoop(deck: number) {
    return this.engine.press(deck, 'loop.size');
  }

  /** The loop set by hand, a press at a time: out of the loop it plays, else its start, then
   * its end. */
  manualLoop(deck: number) {
    const looping = this.engine.deckStatus(deck)?.looping;
    if (looping?.active) return this.engine.press(deck, 'reloop');
    return this.engine.press(deck, looping?.loopInS == null ? 'loop.in' : 'loop.out');
  }

  /** The deck's size, which its sized loop and jumps go by, halved or doubled, and the loop it
   * plays with it. */
  async resizeLoop(deck: number, factor: 0.5 | 2) {
    const way = factor < 1 ? 'halve' : 'double';
    const sized = await this.engine.press(deck, `size.${way}`);
    if (this.engine.deckStatus(deck)?.looping.active) {
      return (await this.engine.press(deck, `loop.${way}`)) && sized;
    }
    return sized;
  }

  /** The tempo fader of `deck` moved to `position` (0 to 1, its middle the track's tempo). */
  moveTempo(deck: number, position: number) {
    return this.engine.perform(`deck${deck + 1}.pitch`, position);
  }

  setSlip(deck: number, enabled: boolean) {
    return this.engine.turn(`deck${deck + 1}.slip`, enabled);
  }

  /** Cues, loops and jumps land on the beat, for every deck. */
  setQuantize(enabled: boolean) {
    return this.engine.turn('general.quantize', enabled);
  }
}

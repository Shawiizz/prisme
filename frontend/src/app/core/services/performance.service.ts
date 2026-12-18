import { Injectable, inject } from '@angular/core';
import { EngineService } from './engine.service';
import { hotOf, markOf } from '../cues';
import type { Cue, Mark } from '../models/backend';

/** What a deck's menu does: reverse, the motor (brake, spinback), the marks of its track. */
@Injectable({ providedIn: 'root' })
export class PerformanceService {
  private readonly engine = inject(EngineService);
  /** The mark `mark` of the intro or the outro of the track on `deck`, if set. */
  mark(deck: number, mark: Mark): Cue | null {
    return this.engine.tracks()[deck]?.cues.find((c) => markOf(c) === mark) ?? null;
  }

  /** The track played backwards at the deck's rate, or forwards again; with slip, it comes
   * back where it would be. */
  setReverse(deck: number, enabled: boolean) {
    return this.engine.turn(`deck${deck + 1}.reverse`, enabled);
  }

  /** A playing deck slows to a stop as a turntable switched off; a stopped one starts softly. */
  brake(deck: number) {
    return this.engine.press(deck, 'brake');
  }

  /** The record spun back while held; let go, it plays on from there. */
  spinBack(deck: number, held: boolean) {
    return this.engine.press(deck, 'spinback', held);
  }
}

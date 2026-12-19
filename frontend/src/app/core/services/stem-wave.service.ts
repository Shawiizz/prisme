import { Injectable } from '@angular/core';
import { DeckStemRows } from './deck-stem-rows';

/** The waveform of each part of a deck's separated track (`stem_rows`, the fine ones). */
@Injectable({ providedIn: 'root' })
export class StemWaveService extends DeckStemRows {
  constructor() {
    super(true);
  }
}

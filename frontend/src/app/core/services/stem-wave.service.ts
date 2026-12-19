import { Injectable } from '@angular/core';
import { DeckStemRows } from './deck-stem-rows';

/** The waveform of each part of a deck's separated track (`stem_waveform`). */
@Injectable({ providedIn: 'root' })
export class StemWaveService extends DeckStemRows {
  constructor() {
    super('stem_waveform');
  }
}

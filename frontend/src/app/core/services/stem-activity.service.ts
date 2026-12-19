import { Injectable } from '@angular/core';
import { DeckStemRows } from './deck-stem-rows';

/** How strongly each part of a deck's separated track shows along it (`stem_rows`). */
@Injectable({ providedIn: 'root' })
export class StemActivityService extends DeckStemRows {
  constructor() {
    super(false);
  }
}

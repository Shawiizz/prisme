import { Injectable, signal } from '@angular/core';
import { TRACKS_DRAG_TYPE } from '../../shared/drag';

/**
 * A track of the library dragged over this window, and the deck under it, where it would load.
 * Followed on the document: it may come from the other window, the decks on a screen of their own.
 */
@Injectable({ providedIn: 'root' })
export class TrackDragService {
  readonly dragged = signal(false);
  /** The deck it would load on, dropped now. */
  readonly over = signal<number | null>(null);

  constructor() {
    document.addEventListener('dragover', (event) => {
      if (event.dataTransfer?.types.includes(TRACKS_DRAG_TYPE)) this.dragged.set(true);
    });
    document.addEventListener('dragleave', (event) => {
      if (event.relatedTarget === null) this.end();
    });
    // its row may be gone from the list by then, and its `dragend` with it: the pointer moves
    // again once the drag is over
    for (const over of ['drop', 'dragend', 'pointermove']) {
      document.addEventListener(over, () => this.end(), { capture: true, passive: true });
    }
  }

  private end() {
    this.dragged.set(false);
    this.over.set(null);
  }
}

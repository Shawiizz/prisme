import { Directive, ElementRef, computed, inject, input } from '@angular/core';
import { fileDropAttribute } from '../../../core/services/file-drop.service';
import { LibraryService } from '../../../core/services/library.service';
import { TrackDragService } from '../../../core/services/track-drag.service';
import { TRACKS_DRAG_TYPE } from '../../../shared/drag';

/** Where a track dragged from the library or the file manager is loaded on deck `deck`. */
@Directive({
  selector: '[appDeckDropTarget]',
  host: {
    '[attr.data-file-drop]': 'fileDrop()',
    '(dragover)': 'dragOver($event)',
    '(dragleave)': 'dragLeave($event)',
    '(drop)': 'drop($event)',
  },
})
export class DeckDropTarget {
  readonly deck = input.required<number>({ alias: 'appDeckDropTarget' });
  private readonly library = inject(LibraryService);
  private readonly drag = inject(TrackDragService);
  private readonly host = inject<ElementRef<HTMLElement>>(ElementRef).nativeElement;
  protected readonly fileDrop = computed(() =>
    fileDropAttribute({ kind: 'deck', deck: this.deck() }),
  );

  protected dragOver(event: DragEvent) {
    if (!event.dataTransfer?.types.includes(TRACKS_DRAG_TYPE)) return;
    event.preventDefault();
    event.dataTransfer.dropEffect = 'copy';
    this.drag.over.set(this.deck());
  }

  protected dragLeave(event: DragEvent) {
    if (this.host.contains(event.relatedTarget as Node | null)) return;
    if (this.drag.over() === this.deck()) this.drag.over.set(null);
  }

  /** The track dragged from the library: a deck plays one. */
  protected drop(event: DragEvent) {
    const path = event.dataTransfer?.getData(TRACKS_DRAG_TYPE);
    if (!path) return;
    event.preventDefault();
    this.library.load(path, this.deck());
  }
}

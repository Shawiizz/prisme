import { Component, computed, inject, input, signal } from '@angular/core';
import { LibraryService } from '../../../core/services/library.service';
import { NavigationService } from '../../../core/services/navigation.service';
import { KeyboardService } from '../../../core/keyboard/keyboard.service';
import { t } from '../../../core/i18n/i18n';
import { TPipe } from '../../../core/i18n/t.pipe';
import { KeyChip } from '../../../shared/key-chip/key-chip';
import { TRACKS_DRAG_TYPE } from '../../../shared/drag';
import { decimal, formatClock } from '../../../shared/time';
import { linkEaseWords, linkWords } from '../../../core/set-link';
import type { SetPane as Pane, SetRow } from '../../../core/models/backend';

/** A track of the list dragged within it: its path. */
const SET_DRAG_TYPE = 'application/x-prisme-set-track';

/**
 * The list a set is built in, pinned over the list shown: its tracks in their order, each told
 * how it follows the one before it. Tracks dragged from the list shown under it, or within it,
 * go where they are dropped; ＋ searches the library for more.
 */
@Component({
  selector: 'app-set-pane',
  templateUrl: './set-pane.html',
  styleUrl: './set-pane.scss',
  imports: [TPipe, KeyChip],
})
export class SetPane {
  readonly set = input.required<Pane>();
  protected readonly library = inject(LibraryService);
  protected readonly navigation = inject(NavigationService);
  protected readonly keyboard = inject(KeyboardService);

  protected readonly decimal = decimal;
  protected readonly linkWords = linkWords;
  protected readonly linkEaseWords = linkEaseWords;

  /** Where a track dragged over would go: before this row, `rows.length` at the end. */
  protected readonly dropAt = signal<number | null>(null);

  protected readonly name = computed(() => {
    const list = this.set().list;
    return list.kind === 'prepare' ? t('Prepare') : list.name;
  });
  protected readonly duration = computed(() => formatClock(this.set().durationS));
  protected readonly tempo = computed(() => {
    const { firstBpm, lastBpm } = this.set();
    if (firstBpm === null || lastBpm === null) return null;
    return `${decimal(firstBpm, 0)} → ${decimal(lastBpm, 0)}`;
  });

  dragStart(event: DragEvent, row: SetRow) {
    event.dataTransfer?.setData(SET_DRAG_TYPE, row.track.path);
  }

  dragOver(event: DragEvent, at: number) {
    const types = event.dataTransfer?.types ?? [];
    if (!types.includes(TRACKS_DRAG_TYPE) && !types.includes(SET_DRAG_TYPE)) return;
    event.preventDefault();
    event.stopPropagation();
    // over a row's lower half: after it
    const box = (event.currentTarget as HTMLElement).getBoundingClientRect();
    const after = at < this.set().rows.length && event.clientY > box.top + box.height / 2;
    this.dropAt.set(at + (after ? 1 : 0));
  }

  drop(event: DragEvent) {
    const at = this.dropAt();
    this.dropAt.set(null);
    if (at === null) return;
    event.preventDefault();
    event.stopPropagation();
    const before = this.set().rows[at]?.track.path ?? null;
    const moved = event.dataTransfer?.getData(SET_DRAG_TYPE);
    if (moved) {
      if (moved !== before) void this.library.placeInSet([moved], before);
    } else if (event.dataTransfer?.getData(TRACKS_DRAG_TYPE)) {
      // the selection of the list shown, the track dragged among it
      void this.library.placeInSet(null, before);
    }
  }

  leave(event: DragEvent) {
    const into = event.relatedTarget as Node | null;
    if (!into || !(event.currentTarget as HTMLElement).contains(into)) this.dropAt.set(null);
  }

  remove(row: SetRow) {
    void this.library.removeFromSet([row.track.path]);
  }

  unpin() {
    void this.library.pinSet(null);
  }
}

import { Component, computed, effect, inject, input, signal } from '@angular/core';
import { LibraryService } from '../../../core/services/library.service';
import { NavigationService } from '../../../core/services/navigation.service';
import { KeyboardService } from '../../../core/keyboard/keyboard.service';
import { t } from '../../../core/i18n/i18n';
import { TPipe } from '../../../core/i18n/t.pipe';
import { KeyChip } from '../../../shared/key-chip/key-chip';
import { TRACKS_DRAG_TYPE } from '../../../shared/drag';
import { decimal, formatClock } from '../../../shared/time';
import { linkEaseWords, linkWords } from '../../../core/set-link';
import { saveSize, savedSize } from '../../../shared/resize';
import type { LinkEase, SetPane as Pane, SetRow } from '../../../core/models/backend';

/** A track of the list dragged within it: its path. */
const SET_DRAG_TYPE = 'application/x-prisme-set-track';
/** How the list is shown, kept between starts. */
const VIEW_KEY = 'prisme.library.setView';
/** The curve's drawing, in the units of its box. */
const CURVE = { width: 1000, height: 200, margin: 24 };

/** A track on the curve: where it is, and how it follows the one before it. */
interface Point {
  x: number;
  y: number;
  row: SetRow;
  place: number;
  /** The line from the track before, coloured by how it follows it. */
  from: { x: number; y: number; ease: LinkEase } | null;
}

/**
 * The list a set is built in, pinned over the list shown: its tracks in their order, each told
 * how it follows the one before it. Tracks dragged from the list shown under it, or within it,
 * go where they are dropped; + searches the library for more.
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
  /** Its tracks listed, or its tempo drawn from the first to the last. */
  protected readonly view = signal<'list' | 'curve'>(
    savedSize<'list' | 'curve'>(VIEW_KEY) === 'curve' ? 'curve' : 'list',
  );
  protected readonly CURVE = CURVE;

  /** The tracks with a tempo on the curve, evenly spaced, the tempos between the lowest and the
   * highest; those without one left out. */
  protected readonly points = computed<Point[]>(() => {
    const rows = this.set().rows;
    const tempos = rows.map((r) => r.track.bpm).filter((bpm): bpm is number => bpm !== null);
    if (!tempos.length) return [];
    const [low, high] = [Math.min(...tempos), Math.max(...tempos)];
    const span = Math.max(high - low, 4);
    const middle = (low + high) / 2;
    const { width, height, margin } = CURVE;
    const x = (at: number) =>
      rows.length === 1 ? width / 2 : margin + (at * (width - 2 * margin)) / (rows.length - 1);
    const y = (bpm: number) => height / 2 - ((bpm - middle) / span) * (height - 2 * margin);
    const points: Point[] = [];
    rows.forEach((row, at) => {
      if (row.track.bpm === null) return;
      const before = points.at(-1);
      points.push({
        x: x(at),
        y: y(row.track.bpm),
        row,
        place: at + 1,
        from: before ? { x: before.x, y: before.y, ease: row.link?.ease ?? 'unknown' } : null,
      });
    });
    return points;
  });
  /** How many tracks follow the one before them roughly. */
  protected readonly rough = computed(
    () => this.set().rows.filter((r) => r.link?.ease === 'rough').length,
  );

  constructor() {
    effect(() => saveSize(VIEW_KEY, this.view()));
  }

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

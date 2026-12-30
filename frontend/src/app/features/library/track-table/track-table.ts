import {
  Component,
  DestroyRef,
  ElementRef,
  afterNextRender,
  computed,
  effect,
  inject,
  linkedSignal,
  signal,
  untracked,
  input,
  viewChild,
} from '@angular/core';
import { EngineService } from '../../../core/services/engine.service';
import { LibraryService, cursorMoved } from '../../../core/services/library.service';
import { PreferencesService } from '../../../core/services/preferences.service';
import { musicalKeyName } from '../../../shared/musical-key';
import { KeyChip } from '../../../shared/key-chip/key-chip';
import { Cover } from '../../../shared/cover/cover';
import { MiniWave } from '../../../shared/mini-wave/mini-wave';
import { showDragged, TRACKS_DRAG_TYPE } from '../../../shared/drag';
import { rowHeight } from '../../../shared/row-height';
import { decimal, deckLetter, formatPitch, formatTime } from '../../../shared/time';
import { percent } from '../../../shared/readout';
import { StemsService } from '../../../core/services/stems.service';
import { TRACK_COLORS, hexColor } from '../../../shared/track-colors';
import { COLUMNS, Column, ColumnId, gridTemplate } from './columns';
import { PreviewKey } from '../preview-key/preview-key';
import { PreviewMarker } from '../preview-marker/preview-marker';
import { TrackMenu, TrackMenuPanel } from '../track-menu/track-menu';
import { t } from '../../../core/i18n/i18n';
import { emptyText } from '../list-labels';
import { TPipe } from '../../../core/i18n/t.pipe';
import { KeyboardService } from '../../../core/keyboard/keyboard.service';
import { Dismiss, overlay } from '../../../shared/overlay';
import { lastName, parentOf, shortPath } from '../../../core/folders';
import { Popover, popoverAbove, popoverAtPointer } from '../../../shared/popover';
import type {
  LibraryRow,
  LibraryView,
  LibraryWindow,
  SortColumn,
} from '../../../core/models/backend';

const STARS = [1, 2, 3, 4, 5];
/** Rows asked for beyond those in view, above and below: a quick scroll shows no gap... */
const OVERSCAN = 30;
/** ...asked again only once the view comes this near the edge of those held: the rows are
 * not drawn again at each row scrolled. */
const REFILL = 10;
/** Once the rows in view are drawn, those of the overscan drawn a frame, each way. */
const ROWS_A_FRAME = 2;
/** How far past an edge of the list the pointer drawing a frame scrolls it each frame, for
 * each px past it. */
const SCROLL_RATE = 0.3;

/** A frame drawn over the rows, in the list's content (px): where it started and the pointer. */
interface Marquee {
  x0: number;
  y0: number;
  x1: number;
  y1: number;
}

/**
 * The tracks being browsed or found, as the backend lists them: only the rows in view are
 * drawn, asked for as the table scrolls. Configurable columns (right-click the header), colour
 * and rating set in place, rows dragged onto crates, decks or within the prepare list.
 */
@Component({
  selector: 'app-track-table',
  host: {
    '[style.--track-columns]': 'template()',
    '[style.--track-columns-narrow]': 'narrowTemplate()',
  },
  templateUrl: './track-table.html',
  styleUrl: './track-table.scss',
  imports: [Cover, KeyChip, MiniWave, PreviewKey, PreviewMarker, TrackMenu, TPipe, Dismiss],
})
export class TrackTable {
  /** The library enlarged: more columns, and the waveform of each track. */
  readonly large = input(false);

  protected readonly library = inject(LibraryService);
  protected readonly engine = inject(EngineService);
  protected readonly stems = inject(StemsService);
  private readonly preferences = inject(PreferencesService);
  private readonly keyboard = inject(KeyboardService);
  private readonly table = viewChild.required<ElementRef<HTMLElement>>('table');

  private readonly scrollTop = signal(0);
  /** The frame that reads the scroll, asked for. */
  private scrollRead = 0;
  private readonly viewHeight = signal(0);
  /** The width the scroll bar takes from the rows (px). */
  protected readonly barWidth = signal(0);
  /** The rows in view. */
  private readonly inView = computed(() => ({
    first: Math.floor(this.scrollTop() / rowHeight()),
    count: Math.ceil(this.viewHeight() / rowHeight()) + 1,
  }));
  /** How many of the rows held are drawn beyond those in view, each way: none at first when most are
   * new (the list in another order), as drawing them all at once stops the screen. */
  private readonly beyond = linkedSignal<LibraryWindow, number>({
    source: this.library.window,
    computation: (now, before) => {
      if (!before) return 0;
      const held = new Set(before.source.rows.map((row) => this.rowKey(row)));
      const fresh = now.rows.filter((row) => !held.has(this.rowKey(row))).length;
      return fresh > now.rows.length / 2 ? 0 : before.value;
    },
  });
  protected readonly shown = computed(() => {
    const held = this.library.window();
    const count = this.library.count();
    let [from, to] = [held.first, held.first + held.rows.length];
    const beyond = this.beyond();
    if (beyond < Infinity) {
      const seen = this.inView();
      from = Math.min(Math.max(from, seen.first - beyond), to);
      to = Math.max(Math.min(to, seen.first + seen.count + beyond), from);
    }
    return {
      rows: held.rows.slice(from - held.first, to - held.first),
      before: from * rowHeight(),
      after: Math.max(0, count - to) * rowHeight(),
    };
  });
  protected readonly deckIndexes = this.engine.deckIndexes;
  protected readonly stars = STARS;
  protected readonly trackColors = TRACK_COLORS;
  protected readonly allColumns = COLUMNS;
  protected readonly letter = deckLetter;
  protected readonly formatTime = formatTime;
  protected readonly decimal = decimal;
  protected readonly keyName = musicalKeyName;
  protected readonly hexColor = hexColor;
  protected readonly parentOf = parentOf;
  protected readonly shortPath = shortPath;
  protected readonly lastName = lastName;

  private readonly hidden = computed(() => new Set(this.preferences.library().hiddenColumns));
  /** The tracks from elsewhere are listed: where each one is says it, not a mark. */
  protected readonly elsewhere = computed(
    () => this.library.source()?.kind === 'elsewhere' && this.library.scope() === 'list',
  );
  /** The tracks listed come from more than one folder: those from elsewhere, or a folder's and
   * those of the folders within it. */
  private readonly scattered = computed(
    () =>
      this.elsewhere() ||
      (this.library.scope() === 'list' && !!this.library.currentFolder()?.folders.length),
  );
  protected readonly columns = computed(() =>
    COLUMNS.filter((c) => {
      if (c.large && !this.large()) return false;
      return c.scattered ? this.scattered() : c.fixed || c.large || !this.hidden().has(c.id);
    }),
  );
  protected readonly template = computed(() =>
    gridTemplate(this.columns(), this.library.ordered()),
  );
  /** The tracks of a narrow table, without the columns shown on a wide one only. */
  protected readonly narrowTemplate = computed(() =>
    gridTemplate(
      this.columns().filter((c) => !c.wide),
      this.library.ordered(),
    ),
  );

  protected readonly columnMenu = signal<Popover | null>(null);
  protected readonly palette = signal<(Popover & { path: string }) | null>(null);
  /** The actions on the selection, opened on one of their panels. */
  protected readonly trackMenu = signal<(Popover & { panel: TrackMenuPanel }) | null>(null);
  protected readonly marquee = signal<Marquee | null>(null);
  /** The frame drawn let go. */
  private endMarquee = () => {};
  /** Row a dragged track would be put before (`null`: the end of the list). */
  protected readonly insertBefore = signal<string | null>(null);

  protected readonly pitchHeader = computed(() =>
    t('Pitch → {deck}', { deck: deckLetter(this.library.reference()) }),
  );
  protected readonly mixTitle = computed(() =>
    t('Sort by how well the tracks follow deck {deck}: key as heard, then tempo', {
      deck: deckLetter(this.library.reference()),
    }),
  );

  protected readonly emptyMessage = computed(() =>
    emptyText(
      this.library.view(),
      this.library.filter(),
      this.keyboard.firstKey('library.prepare'),
    ),
  );

  constructor() {
    overlay(
      () => this.columnMenu() !== null,
      () => this.columnMenu.set(null),
    );
    overlay(
      () => this.palette() !== null,
      () => this.palette.set(null),
    );
    overlay(
      () => this.trackMenu() !== null,
      () => this.trackMenu.set(null),
    );
    // the rows in view and some more asked for as the table scrolls or grows near the edge of
    // those held, once a frame at most; the backend sends them again as they change
    let frame = 0;
    effect(() => {
      const { first, count } = this.inView();
      const held = untracked(this.library.window);
      const end = held.first + held.rows.length;
      const above = held.first === 0 || first - held.first >= REFILL;
      const below = end >= untracked(this.library.count) || end - (first + count) >= REFILL;
      if (held.seq >= 0 && above && below) return;
      cancelAnimationFrame(frame);
      frame = requestAnimationFrame(
        () => void this.library.viewport(Math.max(0, first - OVERSCAN), count + 2 * OVERSCAN),
      );
    });
    effect((onCleanup) => {
      const beyond = this.beyond();
      if (beyond === Infinity) return;
      const whole = this.shown().rows.length === this.library.window().rows.length;
      const next = requestAnimationFrame(() =>
        this.beyond.set(whole ? Infinity : beyond + ROWS_A_FRAME),
      );
      onCleanup(() => cancelAnimationFrame(next));
    });
    // the cursor moved in the list (a key, a controller): its row brought into view
    let before: LibraryView | null = null;
    effect(() => {
      const view = this.library.view();
      const moved = cursorMoved(before, view);
      before = view;
      if (moved && view?.cursor != null) untracked(() => this.scrollTo(view.cursor!));
    });
    effect(() => {
      const top = this.scrollTop();
      const bottom = top + this.viewHeight();
      this.library.sight(Math.floor(top / rowHeight()), Math.ceil(bottom / rowHeight()));
    });
    // another list shown: from its first row
    let source = this.library.source();
    effect(() => {
      const now = this.library.source();
      if (now !== source) this.table().nativeElement.scrollTop = 0;
      source = now;
    });
    const destroyRef = inject(DestroyRef);
    destroyRef.onDestroy(() => {
      cancelAnimationFrame(frame);
      cancelAnimationFrame(this.scrollRead);
      this.endMarquee();
    });
    afterNextRender(() => {
      const table = this.table().nativeElement;
      const measure = () => {
        this.viewHeight.set(table.clientHeight);
        this.barWidth.set(table.offsetWidth - table.clientWidth);
      };
      measure();
      const resized = new ResizeObserver(measure);
      resized.observe(table);
      destroyRef.onDestroy(() => resized.disconnect());
      const cursor = this.library.view()?.cursor;
      if (cursor != null) this.scrollTo(cursor);
    });
  }

  /** The scroll read once a frame, with the frame's own layout: read at each scroll event, it
   * made the page lay itself out again for it, and the list moved at half the screen's rate. */
  scrolled() {
    if (this.scrollRead) return;
    this.scrollRead = requestAnimationFrame(() => {
      this.scrollRead = 0;
      this.scrollTop.set(this.table().nativeElement.scrollTop);
    });
  }

  /** Scrolls the least that shows the row at `index` whole. */
  private scrollTo(index: number) {
    const table = this.table().nativeElement;
    const top = index * rowHeight();
    if (top < table.scrollTop) {
      table.scrollTop = top;
    } else if (top + rowHeight() > table.scrollTop + table.clientHeight) {
      table.scrollTop = top + rowHeight() - table.clientHeight;
    }
  }

  sortMark(column: SortColumn | undefined): string {
    const s = this.library.sort();
    return column && s.column === column ? (s.descending ? '▼' : '▲') : '';
  }

  /** `+2.4 %`, `−0.5 %` */
  pitchText(percent: number): string {
    return formatPitch(1 + percent / 100, 1);
  }

  protected readonly percent = percent;

  /** A set can hold the same track twice: its rows are told apart by play time. */
  rowKey(row: LibraryRow): string {
    return row.playedAtMs === null ? row.path : `${row.path}@${row.playedAtMs}`;
  }

  isShown(column: Column): boolean {
    return column.fixed || !this.hidden().has(column.id);
  }

  toggleColumn(id: ColumnId) {
    this.preferences.set('column', { column: id, shown: this.hidden().has(id) });
  }

  openColumnMenu(event: MouseEvent) {
    event.preventDefault();
    this.columnMenu.set(popoverAtPointer(event));
  }

  openPalette(event: MouseEvent, row: LibraryRow) {
    event.stopPropagation();
    this.palette.set({ ...popoverAtPointer(event), path: row.path });
  }

  setColor(color: number | null) {
    const palette = this.palette();
    this.palette.set(null);
    if (palette) this.library.setColor([palette.path], color);
  }

  /** Click: this track; Ctrl click: add or remove it; Shift click: up to it. */
  click(event: MouseEvent, row: LibraryRow) {
    const pick = event.shiftKey ? 'range' : event.ctrlKey || event.metaKey ? 'toggle' : 'only';
    this.library.select(row, pick);
  }

  /** A press in the empty space under the rows draws a frame, as on the desktop: the rows it
   * covers are picked as it grows, the list scrolling when it goes past an edge. */
  startMarquee(event: PointerEvent) {
    const table = this.table().nativeElement;
    const box = table.getBoundingClientRect();
    const count = this.library.count();
    const inContent = (x: number, y: number) => ({
      x: Math.min(Math.max(x - box.left, 0), table.clientWidth),
      y: Math.min(Math.max(y - box.top, 0) + table.scrollTop, table.scrollHeight),
    });
    const start = inContent(event.clientX, event.clientY);
    const under = start.y >= count * rowHeight();
    if (
      event.button !== 0 ||
      count === 0 ||
      !under ||
      event.clientX >= box.left + table.clientWidth
    )
      return;
    event.preventDefault();
    this.endMarquee();
    table.setPointerCapture(event.pointerId);
    let pointer = { x: event.clientX, y: event.clientY };
    // a press without a drag lets the selection go, as on the desktop
    let picked: string | null = null;
    let frame = 0;
    const follow = () => {
      const past = pointer.y < box.top ? pointer.y - box.top : Math.max(0, pointer.y - box.bottom);
      if (past) table.scrollTop += past * SCROLL_RATE;
      const end = inContent(pointer.x, pointer.y);
      this.marquee.set({ x0: start.x, y0: start.y, x1: end.x, y1: end.y });
      // the rows the frame covers, the one nearest where it started first
      const row = (y: number) => Math.min(Math.floor(y / rowHeight()), count - 1);
      const [from, to] = [row(start.y), row(end.y)];
      const span = end.y < count * rowHeight() ? `${from}:${to}` : '';
      if (span !== picked) {
        picked = span;
        void (span ? this.library.selectSpan(from, to) : this.library.clearSelection());
      }
      frame = requestAnimationFrame(follow);
    };
    const gesture = new AbortController();
    table.addEventListener(
      'pointermove',
      (move) => (pointer = { x: move.clientX, y: move.clientY }),
      { signal: gesture.signal },
    );
    for (const end of ['pointerup', 'pointercancel', 'lostpointercapture']) {
      table.addEventListener(end, () => this.endMarquee(), { signal: gesture.signal });
    }
    this.endMarquee = () => {
      gesture.abort();
      cancelAnimationFrame(frame);
      this.marquee.set(null);
      this.endMarquee = () => {};
    };
    follow();
  }

  /** Right click: the actions on the selection, or on this track alone if it is not in it. */
  openTrackMenu(event: MouseEvent, row: LibraryRow) {
    event.preventDefault();
    this.library.select(row, 'context');
    this.trackMenu.set({ ...popoverAtPointer(event), panel: 'main' });
  }

  /** A button of the selection bar: its panel of the actions, above it. */
  openPanel(event: MouseEvent, panel: TrackMenuPanel) {
    this.trackMenu.set({ ...popoverAbove(event.currentTarget as HTMLElement), panel });
  }

  separateSelection() {
    return this.stems.separate(null);
  }

  /** Dragging a track drags the selection, the track in it: the one dragged onto a deck. */
  dragStart(event: DragEvent, row: LibraryRow) {
    this.library.select(row, 'context');
    if (!event.dataTransfer) return;
    event.dataTransfer.setData(TRACKS_DRAG_TYPE, row.path);
    showDragged(event.dataTransfer, event.currentTarget as HTMLElement, row.title);
  }

  listDragOver(event: DragEvent, before: LibraryRow | null) {
    if (!this.library.reorderable() || !event.dataTransfer?.types.includes(TRACKS_DRAG_TYPE))
      return;
    event.preventDefault();
    event.stopPropagation();
    this.insertBefore.set(before ? this.rowKey(before) : null);
  }

  listDrop(event: DragEvent, before: LibraryRow | null) {
    this.insertBefore.set(null);
    if (!this.library.reorderable() || !event.dataTransfer?.getData(TRACKS_DRAG_TYPE)) return;
    event.preventDefault();
    event.stopPropagation();
    this.library.placeInList(null, before?.path ?? null);
  }
}

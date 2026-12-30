import {
  Component,
  DestroyRef,
  ElementRef,
  afterNextRender,
  booleanAttribute,
  computed,
  effect,
  inject,
  input,
  output,
  signal,
  untracked,
  viewChild,
} from '@angular/core';
import { LibraryService, cursorMoved } from '../../core/services/library.service';
import { LayerService } from '../../core/services/layer.service';
import { PreviewService } from '../../core/services/preview.service';
import { Text, t } from '../../core/i18n/i18n';
import { TPipe } from '../../core/i18n/t.pipe';
import { Cover } from '../../shared/cover/cover';
import { KeyChip } from '../../shared/key-chip/key-chip';
import { Dismiss, overlay } from '../../shared/overlay';
import { Sheet } from '../../shared/sheet';
import { decimal, deckLetter } from '../../shared/time';
import { AutoDjBar } from '../library/auto-dj-bar/auto-dj-bar';
import { ImportDialog } from '../library/import-dialog/import-dialog';
import { LibrarySidebar } from '../library/library-sidebar/library-sidebar';
import { PreviewStrip } from '../library/preview-strip/preview-strip';
import { LIST_LABEL, SEARCH_PLACEHOLDER, emptyText } from '../library/list-labels';
import { PhoneBrowse } from './phone-browse';
import { PhoneFolderPicker } from './phone-folder-picker';
import { TrackMenu } from '../library/track-menu/track-menu';
import { COLUMNS } from '../library/track-table/columns';
import { lastName, parentOf, shortPath } from '../../core/folders';
import type { LibraryRow, LibraryView, SortColumn } from '../../core/models/backend';
import { CloseMark } from '../../shared/close-mark';
import { SearchClear } from '../../shared/search-clear';

/** Height of a row: a finger's, and room for a cover. */
const ROW_PX = 48;
/** Rows drawn beyond the view, each way. */
const OVERSCAN = 6;
/** A finger has left where it landed, then gone far enough to load the track (pixels). */
const MOVED_PX = 10;
const LOAD_PX = 84;

/** What the tracks can be ordered by, as the columns of the table name it. */
const SORTS: readonly { sort: SortColumn; name: Text }[] = COLUMNS.flatMap((c) =>
  c.sort ? [{ sort: c.sort, name: c.name }] : [],
);
const LIST_ORDER = {
  sort: 'order',
  name: () => t('Order of the list'),
} as const;

/** A folder listed over the tracks of the folder browsed, or the one above it (`up`). */
interface FolderRow {
  name: string;
  path: string;
  up: boolean;
}

/** A finger on a track: where it landed, how far it has slid it, and whether it still may tap. */
interface Slide {
  path: string;
  /** Its row's key: a set can hold the track twice. */
  row: string;
  pointer: number;
  x: number;
  y: number;
  dx: number;
  sliding: boolean;
}

/**
 * The library on a phone: what it shows named over it (its lists a touch away), a search and
 * the order, the list or the whole library, then rows: a key to hear the track in the
 * headphones, a cover, the tempo and the key (lit when it fits the deck); a track from outside
 * the music folders marked, or its folder said in their list. A row slid to the right loads on
 * the first deck shown, to the left on the second; touched, it opens what can be done with the
 * track. `peek` is the list the controller's knob moves, over the decks: what shows it and
 * takes it away is the `PhoneBrowse`, and the keys of the row the knob points at load it. Only
 * the rows in view are drawn; the track previewed plays under them.
 */
@Component({
  selector: 'app-phone-library',
  templateUrl: './phone-library.html',
  styleUrl: './phone-library.scss',
  host: {
    '[class.peek]': 'peek()',
    '(pointerdown)': 'browse?.keep()',
    '(keydown)': 'browse?.keep()',
  },
  imports: [
    CloseMark,
    AutoDjBar,
    Cover,
    Dismiss,
    ImportDialog,
    KeyChip,
    LibrarySidebar,
    PhoneFolderPicker,
    PreviewStrip,
    SearchClear,
    Sheet,
    TPipe,
    TrackMenu,
  ],
})
export class PhoneLibrary {
  readonly peek = input(false, { transform: booleanAttribute });
  /** Its key to close it was touched. */
  readonly closed = output<void>();

  protected readonly library = inject(LibraryService);
  private readonly layer = inject(LayerService);
  protected readonly browse = inject(PhoneBrowse, { optional: true });
  protected readonly preview = inject(PreviewService);
  private readonly list = viewChild.required<ElementRef<HTMLElement>>('list');
  private readonly search = viewChild.required<ElementRef<HTMLInputElement>>('search');
  private readonly scrollTop = signal(0);
  private readonly viewHeight = signal(0);

  /** The decks a slide loads on: to the right the first shown, to the left the second. */
  protected readonly right = computed(() => this.layer.decks()[0]);
  protected readonly left = computed(() => this.layer.decks()[1] ?? null);
  /** The row the cursor is on (the one a controller's knob points at), when it is drawn. */
  protected readonly cursorRow = computed(() => {
    const cursor = this.library.view()?.cursor;
    const { first, rows } = this.library.window();
    return cursor == null ? undefined : rows[cursor - first];
  });

  private readonly kind = computed(() => this.library.source()?.kind ?? 'folder');
  /** What the list being browsed is called: its folder, its crate, else its kind. */
  private readonly listName = computed(() => {
    const source = this.library.source();
    if (source?.kind === 'crate') return this.library.crate(source.id)?.name ?? LIST_LABEL.crate();
    if (source?.kind !== 'folder') return LIST_LABEL[this.kind()]();
    return lastName(source.path);
  });
  /** What the tracks shown are: the list's name, or the whole library. */
  protected readonly shownName = computed(() =>
    this.library.scope() === 'list' ? this.listName() : t('Library'),
  );
  protected readonly kindName = computed(() => LIST_LABEL[this.kind()]());
  protected readonly searchPlaceholder = computed(() =>
    this.library.scope() === 'list'
      ? SEARCH_PLACEHOLDER[this.kind()]()
      : t('Search the whole library'),
  );
  /** The tracks from elsewhere are listed: each says its folder under its title. */
  protected readonly elsewhere = computed(
    () => this.kind() === 'elsewhere' && this.library.scope() === 'list',
  );
  protected readonly sorts = computed(() =>
    this.library.ordered() ? [LIST_ORDER, ...SORTS] : SORTS,
  );

  /** The folders come first, while a folder is browsed and nothing is searched. */
  protected readonly folders = computed<FolderRow[]>(() => {
    const folder = this.library.currentFolder();
    if (!folder || this.library.scope() !== 'list' || this.library.filter().trim()) return [];
    const up = folder.up ? [{ name: '..', path: folder.up, up: true }] : [];
    return [...up, ...folder.folders.map((f) => ({ name: f.name, path: f.path, up: false }))];
  });
  protected readonly empty = computed(
    () => this.folders().length === 0 && this.library.count() === 0,
  );
  protected readonly emptyMessage = computed(
    () => this.library.error() ?? emptyText(this.library.view(), this.library.filter(), null),
  );
  /** The tracks under the folders the list would show: those in view and some more each way. */
  private readonly wanted = computed(() => {
    const top = this.scrollTop() - this.folders().length * ROW_PX;
    const first = Math.max(0, Math.floor(top / ROW_PX) - OVERSCAN);
    return { first, count: Math.ceil(this.viewHeight() / ROW_PX) + 2 * OVERSCAN };
  });
  /** The tracks drawn, as the backend gave them, the others spaces of their height. */
  protected readonly window = computed(() => {
    const { first, rows } = this.library.window();
    return {
      rows,
      before: first * ROW_PX,
      after: Math.max(0, this.library.count() - first - rows.length) * ROW_PX,
    };
  });

  protected readonly slide = signal<Slide | null>(null);
  /** The track whose menu is open. */
  protected readonly menu = signal<string | null>(null);
  protected readonly menuPaths = computed(() => {
    const path = this.menu();
    return path ? [path] : [];
  });
  /** The lists of the library are open, to go to another. */
  protected readonly browsing = signal(false);
  /** The list a controller's knob points at, while it goes through the lists. */
  private readonly pointed = computed(() => {
    const view = this.library.view();
    return view?.focus === 'lists' ? view.pointed : null;
  });
  protected readonly importing = signal(false);
  protected readonly pickingFolder = signal(false);

  protected readonly ROW_PX = ROW_PX;
  protected readonly letter = deckLetter;

  constructor() {
    const destroyed = inject(DestroyRef);
    afterNextRender(() => {
      const list = this.list().nativeElement;
      const resized = new ResizeObserver(() => this.viewHeight.set(list.clientHeight));
      resized.observe(list);
      destroyed.onDestroy(() => resized.disconnect());
      const cursor = this.library.view()?.cursor;
      if (cursor != null) this.bringIntoView(cursor, true);
    });
    // the cursor moved in the list (a key, a controller): its row brought into view
    let before: LibraryView | null = null;
    effect(() => {
      const view = this.library.view();
      const moved = cursorMoved(before, view);
      before = view;
      if (moved && view?.cursor != null) untracked(() => this.bringIntoView(view.cursor!));
    });
    // the knob gone over the lists: they rise, the one it points at lit; back on the tracks,
    // they go down
    let first = true;
    effect(() => {
      const pointed = this.pointed();
      if (!first && !this.peek()) untracked(() => this.browsing.set(pointed !== null));
      first = false;
    });
    effect(() => {
      if (this.peek() || !this.library.searchWanted()) return;
      this.search().nativeElement.focus();
      this.library.searchWanted.set(false);
    });
    // what is opened over the list keeps it up
    effect((onCleanup) => {
      const opened =
        this.menu() !== null || this.browsing() || this.importing() || this.pickingFolder();
      if (this.peek() && opened && this.browse) onCleanup(this.browse.hold());
    });
    overlay(
      () => this.menu() !== null,
      () => this.menu.set(null),
    );
    overlay(this.browsing, () => this.browsing.set(false));
    // a list chosen among those of the library is shown, the one already shown too: its panel
    // closes
    effect(() => {
      this.library.listed();
      untracked(() => this.browsing.set(false));
    });
    // the tracks in view asked for as the list scrolls or grows, once a frame at most
    let frame = 0;
    effect(() => {
      const { first, count } = this.wanted();
      cancelAnimationFrame(frame);
      frame = requestAnimationFrame(() => void this.library.viewport(first, count));
    });
    destroyed.onDestroy(() => cancelAnimationFrame(frame));
    effect(() => {
      const top = this.scrollTop() - this.folders().length * ROW_PX;
      const end = Math.ceil((top + this.viewHeight()) / ROW_PX);
      this.library.sight(Math.max(0, Math.floor(top / ROW_PX)), end);
    });
  }

  /** The keyboard of the phone comes over the lower half of the screen: the list rises. */
  protected typing() {
    if (this.peek()) this.browse?.show(true);
  }

  protected scrolled() {
    this.scrollTop.set(this.list().nativeElement.scrollTop);
    this.browse?.keep();
  }

  /** Scrolls the least that shows the track at `index` whole, or puts it in the middle
   * (`centred`) when it is out of view. */
  private bringIntoView(index: number, centred = false) {
    const list = this.list().nativeElement;
    const top = (this.folders().length + index) * ROW_PX;
    const bottom = top + ROW_PX - list.clientHeight;
    if (top >= list.scrollTop && bottom <= list.scrollTop) return;
    if (centred) list.scrollTop = top - (list.clientHeight - ROW_PX) / 2;
    else list.scrollTop = top < list.scrollTop ? top : bottom;
  }

  /** Where a track from elsewhere is: its folder, then where that one is. */
  protected where(path: string): string {
    const folder = parentOf(path);
    const place = parentOf(folder);
    return place === folder ? folder : `${lastName(folder)} · ${shortPath(place)}`;
  }

  protected bpm(row: LibraryRow): string {
    return row.bpm === null ? '' : decimal(row.bpm, 0);
  }

  /** A set can hold the same track twice: its rows are told apart by play time. */
  protected rowKey(row: LibraryRow): string {
    return row.playedAtMs === null ? row.path : `${row.path}@${row.playedAtMs}`;
  }

  /** How far the row of `track` is slid, and the deck it would load on if let go there. */
  protected slid(track: LibraryRow): { dx: number; deck: number | null } | null {
    const slide = this.slide();
    if (!slide?.sliding || slide.row !== this.rowKey(track)) return null;
    return { dx: slide.dx, deck: this.deckAt(slide.dx) };
  }

  /** The deck a row slid by `dx` loads on: none until it has gone far enough. */
  private deckAt(dx: number): number | null {
    if (Math.abs(dx) < LOAD_PX) return null;
    return dx > 0 ? this.right() : this.left();
  }

  protected press(track: LibraryRow, event: PointerEvent) {
    if (event.button !== 0 || this.slide()?.sliding) return;
    const { clientX: x, clientY: y, pointerId: pointer } = event;
    this.slide.set({
      path: track.path,
      row: this.rowKey(track),
      pointer,
      x,
      y,
      dx: 0,
      sliding: false,
    });
  }

  protected move(event: PointerEvent) {
    const slide = this.slide();
    if (!slide || slide.pointer !== event.pointerId) return;
    const dx = event.clientX - slide.x;
    if (!slide.sliding) {
      // sideways first: the row follows the finger; up or down, the list scrolls
      if (Math.abs(dx) < MOVED_PX) return;
      (event.currentTarget as Element).setPointerCapture(event.pointerId);
    }
    // no second deck: nothing to slide to the left for
    this.slide.set({ ...slide, sliding: true, dx: this.left() === null ? Math.max(dx, 0) : dx });
  }

  /** The row pressed is the one the finger lifted from; another finger lifting does nothing. */
  protected release(event: PointerEvent) {
    const slide = this.slide();
    if (!slide || slide.pointer !== event.pointerId) return;
    this.slide.set(null);
    if (!slide.sliding) {
      this.menu.set(slide.path);
      return;
    }
    const deck = this.deckAt(slide.dx);
    if (deck !== null) this.library.load(slide.path, deck);
  }

  /** The finger went on to scroll the list: nothing was touched. */
  protected cancel() {
    this.slide.set(null);
  }

  /** Loads the row the cursor is on. */
  protected loadCursor(deck: number) {
    const row = this.cursorRow();
    if (row) void this.library.load(row.path, deck, row.playedAtMs);
  }

  /** The folder read again: the phone may only now let its music be read. */
  protected async lookAgain() {
    const folder = this.library.currentFolder()?.path ?? this.library.folders()[0]?.path;
    if (folder && (await this.library.openFolder(folder))) await this.library.rescan();
  }
}

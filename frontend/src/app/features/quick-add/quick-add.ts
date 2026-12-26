import {
  Component,
  ElementRef,
  afterNextRender,
  computed,
  effect,
  inject,
  signal,
  untracked,
  viewChild,
} from '@angular/core';
import { LibraryService } from '../../core/services/library.service';
import { NavigationService } from '../../core/services/navigation.service';
import { PreviewService } from '../../core/services/preview.service';
import { QuickAddService } from '../../core/services/quick-add.service';
import { folderName, lastName } from '../../core/folders';
import { sameSource } from '../../core/track-source';
import { t } from '../../core/i18n/i18n';
import { TPipe } from '../../core/i18n/t.pipe';
import { Cover } from '../../shared/cover/cover';
import { KeyChip } from '../../shared/key-chip/key-chip';
import { musicalKeyName } from '../../shared/musical-key';
import { Dismiss, overlay } from '../../shared/overlay';
import { decimal, deckLetter, formatPitch, formatTime } from '../../shared/time';
import { FolderTree } from '../library/library-sidebar/folder-tree';
import { sessionLabel } from '../library/list-labels';
import { PreviewKey } from '../library/preview-key/preview-key';
import type { QuickAddRow, TrackSource } from '../../core/models/backend';
import { CloseMark } from '../../shared/close-mark';
import { SearchClear } from '../../shared/search-clear';

/** The height of a row, in CSS pixels. */
export const ROW = 33;
/** The rows asked for come by this many, before and after those in sight. */
const STEP = 10;
const EXPANDED_KEY = 'prisme.quickAdd.expanded';

/**
 * Adding tracks to the list shown (Ctrl + Shift + A, the list's button or a controller): a
 * pop-up over everything that browses the library on its own, the list behind it left as it
 * is. Its search looks in the whole library; the lists beside it (the collection, the crates,
 * the folders, the history) show their tracks. A click picks a row, Shift + click every row
 * from the last one picked; the tracks picked stay picked from one list to the next and go to
 * the end of the list when the DJ adds them, the pop-up staying open for more.
 */
@Component({
  selector: 'app-quick-add',
  templateUrl: './quick-add.html',
  styleUrl: './quick-add.scss',
  imports: [CloseMark, SearchClear, TPipe, Dismiss, KeyChip, Cover, PreviewKey],
})
export class QuickAdd {
  protected readonly quick = inject(QuickAddService);
  protected readonly library = inject(LibraryService);
  protected readonly preview = inject(PreviewService);
  private readonly navigation = inject(NavigationService);

  private readonly input = viewChild.required<ElementRef<HTMLInputElement>>('input');
  private readonly table = viewChild.required<ElementRef<HTMLElement>>('table');
  protected readonly tree = new FolderTree(EXPANDED_KEY, signal(null));

  protected readonly query = signal('');
  /** The row the keys are on, among those listed. */
  protected readonly active = signal(0);
  /** The lists beside the rows are shown over them, on a window too narrow for both. */
  protected readonly sourcesOpen = signal(false);
  protected readonly historyOpen = signal(false);
  protected readonly foldersOpen = signal(false);
  private readonly scrollTop = signal(0);
  private readonly viewHeight = signal(0);

  protected readonly ROW = ROW;
  protected readonly decimal = decimal;
  protected readonly keyName = musicalKeyName;
  protected readonly sessionLabel = sessionLabel;

  private readonly listed = computed(() => this.quick.view()?.listed ?? 0);
  protected readonly first = computed(() => this.quick.view()?.first ?? 0);
  protected readonly before = computed(() => this.first() * ROW);
  protected readonly after = computed(
    () => Math.max(0, this.quick.count() - this.first() - this.quick.rows().length) * ROW,
  );
  protected readonly searching = computed(() => (this.quick.view()?.search ?? '') !== '');
  protected readonly pitchHeader = computed(() =>
    t('Pitch → {deck}', { deck: deckLetter(this.library.reference()) }),
  );

  /** The list the tracks go to, by its name. */
  protected readonly targetName = computed(() => {
    const target = this.quick.view()?.target;
    return !target || target.kind === 'prepare' ? t('Prepare') : target.name;
  });
  /** The list shown in the rows, by its name. */
  protected readonly listName = computed(() => {
    const view = this.quick.view();
    if (!view) return '';
    if (view.search !== '') return t('Whole library');
    const source = view.source;
    switch (source.kind) {
      case 'collection':
        return t('Collection');
      case 'prepare':
        return t('Prepare');
      case 'elsewhere':
        return t('Elsewhere');
      case 'crate':
        return this.library.crate(source.id)?.name ?? '';
      case 'history': {
        const session = this.library.sessions().find((s) => s.id === source.id);
        return session ? sessionLabel(session.startedAtMs) : '';
      }
      case 'folder': {
        const root = this.library.folders().find((f) => f.path === source.path);
        return root ? folderName(root) : lastName(source.path);
      }
    }
  });
  protected readonly addLabel = computed(() => {
    const n = this.quick.picked();
    if (n === 0) return t('Add tracks');
    return n === 1 ? t('Add 1 track') : t('Add {n} tracks', { n });
  });
  protected readonly emptyMessage = computed(() =>
    this.searching() ? t('No analysed track matches') : t('No track here'),
  );
  /** The rows asked for: those in sight, a few more each side. */
  private readonly asked = computed(
    () => {
      const seen = Math.floor(this.scrollTop() / ROW / STEP) * STEP;
      const rows = Math.ceil(this.viewHeight() / ROW);
      return { first: Math.max(0, seen - STEP), count: rows + 3 * STEP };
    },
    { equal: (a, b) => a.first === b.first && a.count === b.count },
  );

  constructor() {
    overlay(
      () => true,
      () => this.close(),
      { back: false },
    );
    afterNextRender(() => {
      this.input().nativeElement.focus();
      const table = this.table().nativeElement;
      this.viewHeight.set(table.clientHeight);
      new ResizeObserver(() => this.viewHeight.set(table.clientHeight)).observe(table);
    });
    effect(() => {
      const { first, count } = this.asked();
      untracked(() => void this.quick.window(first, count));
    });
    // another list, or another search: its rows from the top
    effect(() => {
      this.listed();
      untracked(() => {
        this.active.set(0);
        this.table().nativeElement.scrollTop = 0;
      });
    });
    void this.quick.open();
  }

  protected type(text: string) {
    this.query.set(text);
    void this.quick.search(text);
  }

  protected choose(source: TrackSource) {
    this.query.set('');
    this.sourcesOpen.set(false);
    void this.quick.show(source);
  }

  protected isCurrent(source: TrackSource): boolean {
    const view = this.quick.view();
    return !!view && view.search === '' && sameSource(view.source, source);
  }

  protected scrolled() {
    this.scrollTop.set(this.table().nativeElement.scrollTop);
  }

  protected rowClick(event: MouseEvent, row: QuickAddRow, at: number) {
    this.active.set(at);
    if (!row.added) void this.quick.pick(at, event.shiftKey ? 'range' : 'toggle');
  }

  protected rowAdd(row: QuickAddRow, at: number) {
    if (!row.added) void this.quick.add(at);
  }

  protected key(event: KeyboardEvent) {
    const target = event.target as HTMLElement;
    const typing = target === this.input().nativeElement;
    const onButton = target.tagName === 'BUTTON';
    const page = Math.max(1, Math.floor(this.viewHeight() / ROW) - 1);
    const moves: Record<string, number> = {
      ArrowDown: 1,
      ArrowUp: -1,
      PageDown: page,
      PageUp: -page,
    };
    if (event.key in moves) {
      if (!typing && onButton) return;
      event.preventDefault();
      this.table().nativeElement.focus({ preventScroll: true });
      // from the search, the first key only brings the keys to the rows
      if (!typing) this.move(moves[event.key]);
    } else if ((event.key === 'Home' || event.key === 'End') && !typing && !onButton) {
      event.preventDefault();
      this.move(event.key === 'Home' ? -this.quick.count() : this.quick.count());
    } else if (event.key === 'Enter' && !onButton) {
      event.preventDefault();
      this.addPicked();
    } else if (event.key === ' ' && !typing && !onButton) {
      event.preventDefault();
      this.pickActive();
    } else if (event.key === 'a' && (event.ctrlKey || event.metaKey) && !typing) {
      event.preventDefault();
      void this.quick.pickAll();
    } else if (event.key.length === 1 && !typing && !onButton && !event.ctrlKey && !event.metaKey) {
      this.input().nativeElement.focus();
    }
  }

  /** Puts the tracks picked in the list; the row the keys are on if none is picked. */
  protected addPicked() {
    if (this.quick.picked() > 0) void this.quick.add(null);
    else if (this.quick.count() > 0) void this.quick.add(this.active());
  }

  protected pitchText(percent: number): string {
    return formatPitch(1 + percent / 100, 1);
  }

  protected duration(seconds: number): string {
    return seconds > 0 ? formatTime(seconds).slice(0, -2) : '';
  }

  protected close() {
    this.navigation.quickAdd.set(false);
  }

  private pickActive() {
    const row = this.quick.rows()[this.active() - this.first()];
    if (row && !row.added) void this.quick.pick(this.active(), 'toggle');
  }

  private move(steps: number) {
    const count = this.quick.count();
    if (count === 0) return;
    const at = Math.min(Math.max(this.active() + steps, 0), count - 1);
    this.active.set(at);
    const table = this.table().nativeElement;
    const top = at * ROW;
    if (top < table.scrollTop) table.scrollTop = top;
    else if (top + ROW > table.scrollTop + table.clientHeight)
      table.scrollTop = top + ROW - table.clientHeight;
  }
}

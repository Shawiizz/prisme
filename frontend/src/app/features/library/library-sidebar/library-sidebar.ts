import {
  Component,
  ElementRef,
  afterRenderEffect,
  computed,
  effect,
  inject,
  output,
  signal,
  viewChild,
} from '@angular/core';
import { LibraryService } from '../../../core/services/library.service';
import { AutoDjService } from '../../../core/services/auto-dj.service';
import { TRACKS_DRAG_TYPE } from '../../../shared/drag';
import { FileDropService, fileDropAttribute } from '../../../core/services/file-drop.service';
import { shortPath } from '../../../core/folders';
import { PHONE } from '../../../core/platform';
import { Dismiss, overlay } from '../../../shared/overlay';
import { Popover, popoverAtPointer, popoverBeside } from '../../../shared/popover';
import { FolderRow, FolderTree } from './folder-tree';
import { SmartCrateDialog } from '../smart-crate-dialog/smart-crate-dialog';
import { t } from '../../../core/i18n/i18n';
import { sessionLabel } from '../list-labels';
import { TPipe } from '../../../core/i18n/t.pipe';
import { dragSize, saveSize, savedSize } from '../../../shared/resize';
import type { Crate, MusicFolder } from '../../../core/models/backend';

type Deletable = 'crate' | 'session';
type DropTarget = number | 'prepare';
type Foldable = 'folders' | 'crates' | 'history';
type FolderAction = 'show' | 'rescan' | 'remove' | 'exclude' | 'include';

const FOLDED_KEY = 'prisme.sidebar.folded';
const EXPANDED_KEY = 'prisme.sidebar.expanded';

/** The sections with a line above them to drag: it parts them from the section over it. */
type Sized = 'folders' | 'history';
const SECTIONS: Foldable[] = ['crates', 'folders', 'history'];
const HEIGHTS_KEY = 'prisme.sidebar.heights';
/** A section keeps its header and a row. */
const LEAST_HEIGHT = 64;

/** The sections folded at first: the folders and the history are looked for now and then, the
 * crates and the lists are what a set is made with. */
const FOLDED_AT_FIRST: Foldable[] = ['folders', 'history'];

/** The sections the user folded, as left last time. */
function savedFolded(): Foldable[] {
  try {
    const saved: unknown = JSON.parse(
      localStorage.getItem(FOLDED_KEY) ?? JSON.stringify(FOLDED_AT_FIRST),
    );
    return Array.isArray(saved)
      ? saved.filter((s): s is Foldable => s === 'folders' || s === 'crates' || s === 'history')
      : [];
  } catch {
    return [];
  }
}

/**
 * Left panel of the library: the prepare list, the crates (tracks are dropped on them), the
 * music folders as trees and the tracks from elsewhere after them, and the history of the sets,
 * the last three foldable (the folders and the history folded at first). Files from the
 * file manager are dropped on the prepare list and the crates too, folders on the music
 * folders. A phone picks a folder to add in its own sheet (`pickFolder`).
 */
/** How long a delete key asked for waits for its second press (ms). */
const ARMED_MS = 4000;

@Component({
  selector: 'app-library-sidebar',
  templateUrl: './library-sidebar.html',
  styleUrl: './library-sidebar.scss',
  imports: [Dismiss, SmartCrateDialog, TPipe],
  host: { '(document:pointerdown)': 'disarmElsewhere($event)' },
})
export class LibrarySidebar {
  /** On a phone: a folder to add is to be picked. */
  readonly pickFolder = output<void>();

  protected readonly PHONE = PHONE;
  protected readonly library = inject(LibraryService);
  protected readonly drops = inject(FileDropService);
  protected readonly tree = new FolderTree(EXPANDED_KEY, this.library.currentFolder);
  protected readonly fileDrop = fileDropAttribute;
  protected readonly crates = this.library.crates;
  protected readonly sessions = this.library.sessions;
  protected readonly lists = this.library.lists;
  /** The list a controller's knob points at, while it goes through the lists. */
  protected readonly pointed = computed(() => {
    const view = this.library.view();
    if (view?.focus !== 'lists') return null;
    return view.pointed.kind === 'prepare' ? 'prepare' : view.pointed.id;
  });
  /** Playing the prepare list, said beside it wherever the library is. */
  protected readonly autoDj = inject(AutoDjService);

  /** The smart crate dialog, open on a crate (`null`: a new one). */
  protected readonly smartDialog = signal<{ crate: Crate | null } | null>(null);
  /** Crate whose name is being typed: `'new'` for a crate being created. */
  protected readonly editing = signal<number | 'new' | null>(null);
  /** Item whose delete button was clicked once: a second click deletes it. */
  private readonly armed = signal<{ kind: Deletable; id: number } | null>(null);
  private readonly folded = signal<Foldable[]>(savedFolded());
  /** The heights the sections had as the DJ last dragged a line between them (px): they share
   * the column in those proportions. A section without one takes what its rows need, and its
   * share of the room left. */
  protected readonly heights = signal<Partial<Record<Foldable, number>>>(
    savedSize(HEIGHTS_KEY) ?? {},
  );
  private readonly host: HTMLElement = inject(ElementRef).nativeElement;
  /** Where dragged tracks would go: a crate or the prepare list. */
  protected readonly dropTarget = signal<DropTarget | null>(null);
  private readonly nameInput = viewChild<ElementRef<HTMLInputElement>>('nameInput');

  /** The menu of a music folder, opened from its button. */
  protected readonly folderMenu = signal<(Popover & { row: FolderRow }) | null>(null);

  /** The folder browsed, lit in the tree. */
  protected readonly currentFolder = computed(() => this.library.currentFolder()?.path ?? null);

  constructor() {
    effect(() => {
      const input = this.nameInput()?.nativeElement;
      input?.focus();
      input?.select();
    });
    overlay(
      () => this.folderMenu() !== null,
      () => this.folderMenu.set(null),
    );
    // a delete asked for and not confirmed: forgotten with Escape, a press elsewhere, or
    // after a while
    overlay(
      () => this.armed() !== null,
      () => this.armed.set(null),
    );
    effect((cleanup) => {
      if (this.armed() === null) return;
      const forgotten = setTimeout(() => this.armed.set(null), ARMED_MS);
      cleanup(() => clearTimeout(forgotten));
    });
    // the list the knob points at kept in sight
    afterRenderEffect(() => {
      if (this.pointed() === null) return;
      this.host.querySelector('.item.pointed')?.scrollIntoView({ block: 'nearest' });
    });
  }

  /** Drags the line above `section`: it takes from the open section over it what it grows by,
   * and gives it back as the line goes down, the other sections as they are. */
  resize(event: PointerEvent, section: Sized) {
    const open = SECTIONS.filter((s) => !this.isFolded(s));
    const over = open[open.indexOf(section) - 1];
    if (over === undefined) return;
    const height = (s: Foldable) =>
      Math.round(this.host.querySelector(`:scope > section.${s}`)!.getBoundingClientRect().height);
    const from = Object.fromEntries(open.map((s) => [s, height(s)])) as Record<Foldable, number>;
    const both = from[over] + from[section];
    dragSize(
      event,
      from[section],
      'y',
      (wanted) => {
        const tall = Math.round(Math.min(Math.max(wanted, LEAST_HEIGHT), both - LEAST_HEIGHT));
        this.heights.update((h) => ({ ...h, ...from, [section]: tall, [over]: both - tall }));
        saveSize(HEIGHTS_KEY, this.heights());
      },
      -1,
    );
  }

  /** The sections back to the heights they take by themselves. */
  unsize() {
    this.heights.set({});
    saveSize(HEIGHTS_KEY, this.heights());
  }

  /** Folded by the DJ, the crates open while the knob points at one. */
  isFolded(section: Foldable): boolean {
    if (section === 'crates' && typeof this.pointed() === 'number') return false;
    return this.folded().includes(section);
  }

  toggle(section: Foldable) {
    this.folded.update((f) =>
      f.includes(section) ? f.filter((s) => s !== section) : [...f, section],
    );
    try {
      localStorage.setItem(FOLDED_KEY, JSON.stringify(this.folded()));
    } catch {
      // storage unavailable: folded until the next start only
    }
  }

  /** Where a music folder is, said under its name. */
  place(folder: MusicFolder): string {
    const path = shortPath(folder.path);
    return folder.present ? path : `${path} · ${t('unplugged')}`;
  }

  /** A folder on a drive not plugged in, or left out of the library, cannot be browsed. */
  openFolder(row: FolderRow) {
    if (row.root?.present !== false && !row.excluded) this.library.openFolder(row.path);
  }

  /** The menu of a folder, beside its ⋯ key. */
  openFolderMenu(event: MouseEvent, row: FolderRow) {
    this.folderMenu.set({ ...popoverBeside(event.currentTarget as HTMLElement), row });
  }

  /** The menu of a folder, where it was clicked with the right button. */
  openFolderMenuAt(event: MouseEvent, row: FolderRow) {
    event.preventDefault();
    this.folderMenu.set({ ...popoverAtPointer(event), row });
  }

  /** Does what was chosen in the menu of a folder, and closes it. */
  fromFolderMenu(action: FolderAction) {
    const row = this.folderMenu()?.row;
    this.folderMenu.set(null);
    if (!row) return;
    if (action === 'show') this.library.showInFileManager(row.path);
    else if (action === 'rescan') void this.library.rescan();
    else if (action === 'exclude') void this.library.excludeFolder(row.path);
    else if (action === 'include') void this.library.includeFolder(row.path);
    else if (row.root) this.library.removeFolder(row.root);
  }

  newCrate() {
    if (this.isFolded('crates')) this.toggle('crates');
    this.editing.set('new');
  }

  open(id: number) {
    this.armed.set(null);
    this.library.open({ kind: 'crate', id });
  }

  protected readonly sessionLabel = sessionLabel;

  async commitEdit(text: string) {
    const editing = this.editing();
    this.editing.set(null);
    const name = text.trim();
    if (!name || editing === null) return;
    if (editing === 'new') await this.library.createCrate(name);
    else await this.library.renameCrate(editing, name);
  }

  /** A press anywhere but on the delete key asked for forgets it. */
  protected disarmElsewhere(event: PointerEvent) {
    if (this.armed() !== null && !(event.target as Element | null)?.closest('.delete.armed')) {
      this.armed.set(null);
    }
  }

  isArmed(kind: Deletable, id: number): boolean {
    const armed = this.armed();
    return armed?.kind === kind && armed.id === id;
  }

  delete(kind: Deletable, id: number) {
    if (!this.isArmed(kind, id)) {
      this.armed.set({ kind, id });
      return;
    }
    this.armed.set(null);
    if (kind === 'crate') this.library.deleteCrate(id);
    else this.library.deleteSession(id);
  }

  /** A smart crate picks its own tracks: nothing can be dropped on it. */
  dragOverCrate(event: DragEvent, crate: Crate) {
    if (!crate.rules) this.dragOver(event, crate.id);
  }

  dragOver(event: DragEvent, target: DropTarget) {
    if (!event.dataTransfer?.types.includes(TRACKS_DRAG_TYPE)) return;
    event.preventDefault();
    event.dataTransfer.dropEffect = 'copy';
    this.dropTarget.set(target);
  }

  /** Tracks of the table dropped: the selection they were dragged from goes there. */
  drop(event: DragEvent, target: DropTarget) {
    this.dropTarget.set(null);
    if (!event.dataTransfer?.getData(TRACKS_DRAG_TYPE)) return;
    event.preventDefault();
    if (target === 'prepare') this.library.addToPrepare(null);
    else this.library.addToCrate(target, null);
  }
}

import {
  Component,
  DestroyRef,
  ElementRef,
  computed,
  effect,
  inject,
  input,
  signal,
  untracked,
  viewChild,
} from '@angular/core';
import { EngineService } from '../../core/services/engine.service';
import { LibraryService } from '../../core/services/library.service';
import { PreferencesService } from '../../core/services/preferences.service';
import { StemsService } from '../../core/services/stems.service';
import { PreviewService } from '../../core/services/preview.service';
import { AnalysisStatus } from './analysis-status/analysis-status';
import { AutoDjBar } from './auto-dj-bar/auto-dj-bar';
import { LibrarySidebar } from './library-sidebar/library-sidebar';
import { PreviewStrip } from './preview-strip/preview-strip';
import { dragSize, saveSize, savedSize } from '../../shared/resize';
import { TrackTable } from './track-table/track-table';
import { TPipe } from '../../core/i18n/t.pipe';
import { KeyboardService } from '../../core/keyboard/keyboard.service';
import { NavigationService } from '../../core/services/navigation.service';
import { ViewService } from '../../core/services/view.service';
import { LIST_LABEL, SEARCH_PLACEHOLDER } from './list-labels';
import { PathStep, folderName, lastName, stepsFrom } from '../../core/folders';
import { Dismiss, overlay } from '../../shared/overlay';
import { SearchClear } from '../../shared/search-clear';

/** How long "up to date" stays once a rescan asked for has ended (ms). */
const RESCANNED_MS = 3000;

/** The width of the side panel, as it is at first and as the DJ may set it (px). */
const SIDE_WIDTH = 230;
const SIDE_WIDTHS = { min: 180, max: 520 };
const SIDE_WIDTH_KEY = 'prisme.library.sideWidth';

/** Crates, history and folders (left); search, analysis progress, the way to the folder
 * browsed and tracks (right). */
@Component({
  selector: 'app-library',
  templateUrl: './library.html',
  styleUrl: './library.scss',
  imports: [
    AnalysisStatus,
    AutoDjBar,
    LibrarySidebar,
    PreviewStrip,
    SearchClear,
    TrackTable,
    TPipe,
    Dismiss,
  ],
})
export class Library {
  /** Enlarged: the decks are one line each above it, and the list shows more of each track. */
  readonly large = input(false);
  protected readonly SIDE_WIDTH = SIDE_WIDTH;
  /** The width of the side panel, kept from one start to the next. */
  protected readonly sideWidth = signal(savedSize<number>(SIDE_WIDTH_KEY) ?? SIDE_WIDTH);
  protected readonly keyboard = inject(KeyboardService);
  protected readonly library = inject(LibraryService);
  protected readonly preferences = inject(PreferencesService);
  protected readonly navigation = inject(NavigationService);
  protected readonly view = inject(ViewService);
  /** The list shown takes tracks by hand, in an order of its own: the prepare list, a crate not
   * a smart one. */
  protected readonly takesTracks = computed(() => {
    const source = this.library.source();
    if (this.library.scope() !== 'list') return false;
    if (source?.kind === 'prepare') return true;
    return (
      source?.kind === 'crate' && !this.library.crates().find((c) => c.id === source.id)?.rules
    );
  });
  protected readonly engine = inject(EngineService);
  protected readonly stems = inject(StemsService);
  protected readonly preview = inject(PreviewService);
  private readonly search = viewChild.required<ElementRef<HTMLInputElement>>('search');

  /** The menu of what is done to the library as a whole, open. */
  protected readonly moreOpen = signal(false);
  protected readonly progress = this.library.progress;
  protected readonly rescanning = this.library.rescanning;
  /** A rescan asked for ended a moment ago. */
  protected readonly rescanned = signal(false);
  private rescannedTimer: ReturnType<typeof setTimeout> | undefined;
  /** A progress is shown, which takes the room of the count: the list tells it anyway. */
  protected readonly busy = computed(
    () => this.progress().running || !!this.stems.state()?.progress.running,
  );

  private readonly kind = computed(() => this.library.source()?.kind ?? 'folder');
  protected readonly listLabel = computed(() => LIST_LABEL[this.kind()]());
  protected readonly searchPlaceholder = computed(() => SEARCH_PLACEHOLDER[this.kind()]());

  /** The folders from the music folder down to the one browsed, as a file manager's address
   * bar shows them. */
  protected readonly steps = computed((): PathStep[] => {
    const folder = this.library.currentFolder();
    if (!folder) return [];
    const root = this.library.folders().find((f) => f.path === folder.root);
    if (!root) return [{ name: lastName(folder.path), path: folder.path }];
    const [top, ...below] = stepsFrom(root.path, folder.path);
    return [{ ...top, name: folderName(root) }, ...below];
  });
  /** There is a folder above the one browsed, inside its music folder. */
  protected readonly canGoUp = computed(() => !!this.library.currentFolder()?.up);

  protected resizeSide(event: PointerEvent) {
    dragSize(event, this.sideWidth(), 'x', (width) =>
      this.sideWidth.set(Math.min(Math.max(width, SIDE_WIDTHS.min), SIDE_WIDTHS.max)),
    );
  }

  constructor() {
    overlay(this.moreOpen, () => this.moreOpen.set(false));
    effect(() => saveSize(SIDE_WIDTH_KEY, this.sideWidth()));
    effect(() => {
      if (!this.library.searchWanted()) return;
      this.search().nativeElement.focus();
      this.library.searchWanted.set(false);
    });
    // the tracks are compared with the deck that plays, the first one when several do
    effect(() => {
      const playing = this.engine.deckIndexes().find((d) => this.engine.deckStatus(d)?.playing);
      if (playing !== undefined && playing !== untracked(this.library.reference))
        void this.library.compareWith(playing);
    });
    let rescans = this.library.rescans();
    effect(() => {
      if (this.library.rescans() === rescans) return;
      rescans = this.library.rescans();
      this.rescanned.set(true);
      clearTimeout(this.rescannedTimer);
      this.rescannedTimer = setTimeout(() => this.rescanned.set(false), RESCANNED_MS);
    });
    inject(DestroyRef).onDestroy(() => clearTimeout(this.rescannedTimer));
  }

  protected startRescan() {
    this.moreOpen.set(false);
    this.rescanned.set(false);
    void this.library.rescan();
  }
}

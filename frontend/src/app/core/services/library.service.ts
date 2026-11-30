import { Injectable, computed, effect, inject, signal, untracked } from '@angular/core';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { open } from '@tauri-apps/plugin-dialog';
import { EngineService } from './engine.service';
import { ExportService, ListRef } from './export.service';
import { HistoryService } from './history.service';
import { NavigationService } from './navigation.service';
import { attempt, errorText } from '../errors';
import { folderName } from '../folders';
import { t } from '../i18n/i18n';
import { ConfirmService } from '../../shared/confirm/confirm';
import { same } from '../same';
import type {
  AnalysisProgress,
  DirListing,
  HistorySession,
  LibraryMenu,
  LibraryRow,
  LibraryView,
  LibraryWindow,
  MusicFolder,
  RowPick,
  SearchScope,
  SmartRules,
  SortColumn,
  StoragePlace,
  TrackSource,
  PinnedList,
  QuickAdd,
} from '../models/backend';

const NO_WINDOW: LibraryWindow = { seq: -1, first: 0, rows: [] };

/** Whether the cursor went to another row of the list shown `before`, which `now` shows the
 * same way: a key or a controller moved it, not rows coming, going or moving before it. */
export function cursorMoved(before: LibraryView | null, now: LibraryView | null): boolean {
  return (
    !!before && !!now && now.cursorMoves !== before.cursorMoves && now.listed === before.listed
  );
}

/**
 * The library as the backend browses it: the list shown, its search, its sort and the rows
 * picked live in the backend, which tells them with the status (`controls.library`) and gives
 * the rows the table draws as it scrolls (`viewport`); each gesture here is a command sent in
 * turn with the app's actions. The lists of the side panel come the same way
 * (`controls.lists`), and the music folders with how far their analysis is (`controls.folders`).
 */
@Injectable({ providedIn: 'root' })
export class LibraryService {
  private readonly engine = inject(EngineService);
  private readonly history = inject(HistoryService);
  private readonly exports = inject(ExportService);
  private readonly confirm = inject(ConfirmService);
  private readonly navigation = inject(NavigationService);

  private readonly told = computed(() => this.engine.told().folders);
  /** The folders whose tracks make the library, the main one first. */
  readonly folders = computed(() => this.told().folders);
  /** The main music folder. */
  readonly root = computed(() => this.folders().find((f) => f.main)?.path ?? null);
  /** The folders in them left out of the library, with what they hold. */
  readonly excluded = computed(() => this.told().excluded);
  readonly error = signal<string | null>(null);
  readonly progress = computed<AnalysisProgress>(() => this.told().progress);
  /** A rescan the DJ asked for runs. */
  readonly rescanning = computed(() => this.told().rescanning);
  /** How many rescans the DJ asked for ended. */
  readonly rescans = computed(() => this.told().rescans);
  /** The library's database could not be opened: what changes is lost at exit. */
  readonly inMemory = computed(() => this.told().inMemory);
  /** The genres of the library, the most common first (loaded on demand). */
  readonly genres = signal<string[]>([]);
  /** The search is wanted with the focus: the view showing it gives it, and says so. */
  readonly searchWanted = signal(false);

  /** The list browsed, as the backend told it last. */
  readonly view = signal<LibraryView | null>(null);
  /** The rows the table draws, as the backend gave them last. */
  readonly window = signal<LibraryWindow>(NO_WINDOW);
  /** The crates, the sets, the prepare list and the tracks from elsewhere, as the side panel
   * shows them. */
  readonly lists = computed(() => this.engine.told().lists, { equal: same });
  /** What is typed in the search while it has the focus: shown rather than the search applied,
   * which follows a keystroke behind. */
  private readonly typing = signal<string | null>(null);
  readonly filter = computed(() => this.typing() ?? this.view()?.filter ?? '');

  readonly source = computed(() => this.view()?.source ?? null, { equal: same });
  readonly scope = computed<SearchScope>(() => this.view()?.scope ?? 'list');
  readonly sort = computed(() => this.view()?.sort ?? { column: 'title', descending: false }, {
    equal: same,
  });
  readonly count = computed(() => this.view()?.count ?? 0);
  /** Moves each time a list is shown, searched, sorted or scoped, the same one again too. */
  readonly listed = computed(() => this.view()?.listed ?? 0);
  /** Whether the list has an order of its own (shown in a `#` column). */
  readonly ordered = computed(() => this.view()?.ordered ?? false);
  /** Whether the rows can be dragged to another place: the prepare list in its order. */
  readonly reorderable = computed(() => this.view()?.reorderable ?? false);
  /** The deck the tracks are compared with: compatible keys, pitch to match. */
  readonly reference = computed(() => this.view()?.reference ?? 0);
  readonly crates = computed(() => this.lists().crates);
  readonly sessions = computed(() => this.lists().sessions);
  /** The crate being browsed, if any. */
  readonly currentCrate = computed(() => {
    const source = this.source();
    return source?.kind === 'crate' ? source.id : null;
  });
  /** The history session being browsed, if any. */
  readonly currentSession = computed(() => {
    const source = this.source();
    return source?.kind === 'history' ? source.id : null;
  });
  /** The folder being browsed, if any. */
  readonly currentFolder = computed(() => this.view()?.folder ?? null, { equal: same });
  /** The folders whose folders or tracks changed on the disk, as last told. */
  readonly changedFolders = signal<readonly string[]>([]);

  constructor() {
    effect(() => {
      const view = this.engine.controls()?.library;
      if (view) untracked(() => this.take(view));
    });
  }

  /** Listens for the folders that change on the disk. */
  async init(): Promise<void> {
    await listen<string[]>('folders-changed', ({ payload }) => this.changedFolders.set(payload));
  }

  /** The crate `id`, if there is one. */
  crate(id: number) {
    return this.crates().find((c) => c.id === id);
  }

  /** Shows `source`; `false` if it cannot be read (a folder gone). */
  open(source: TrackSource): Promise<boolean> {
    return this.attempt(() => this.engine.ordered('library_open', { source }));
  }

  openFolder(path: string): Promise<boolean> {
    return this.open({ kind: 'folder', path });
  }

  /** The folder above the one shown, inside its music folder. */
  up(): Promise<boolean> {
    return this.attempt(() => this.engine.ordered('library_up'));
  }

  /** Searches for what is typed, at each key: the list comes back searched at once. */
  async setFilter(text: string) {
    this.typing.set(text);
    try {
      this.take(await this.engine.ordered<LibraryView>('library_filter', { text }));
    } catch (e) {
      this.error.set(errorText(e));
    }
  }

  /** The search lost the focus: it shows the search applied. */
  endTyping() {
    this.typing.set(null);
  }

  setScope(scope: SearchScope) {
    return this.attempt(() => this.engine.ordered('library_scope', { scope }));
  }

  /** Click on a column title: sort by it, again to reverse. */
  sortBy(column: SortColumn) {
    return this.attempt(() => this.engine.ordered('library_sort', { column }));
  }

  /** Picks `row` as `pick` says: alone, added or taken out (Ctrl), up to it (Shift), or alone
   * unless it is in the selection (a right click, a drag). */
  select(row: LibraryRow, pick: RowPick) {
    const { path, playedAtMs } = row;
    return this.attempt(() => this.engine.ordered('library_select', { path, playedAtMs, pick }));
  }

  /** Picks the rows listed from `from` to `to` (their places in the list), a frame drawn over
   * them: the cursor on `to`. */
  selectSpan(from: number, to: number) {
    return this.attempt(() => this.engine.ordered('library_select_span', { from, to }));
  }

  clearSelection() {
    return this.engine.perform('library.clearSelection', 1);
  }

  compareWith(deck: number) {
    return this.attempt(() => this.engine.ordered('library_compare_with', { deck }));
  }

  /** The table shows `count` rows from the `first`: they come at once, and again as they change.
   * Asked on the page's clock, which goes on across a reload: a window asked before the last,
   * come late, is not shown. */
  async viewport(first: number, count: number) {
    const asked = performance.timeOrigin + performance.now();
    const window = await invoke<LibraryWindow>('library_viewport', { first, count, asked });
    if (window.seq > this.window().seq) this.window.set(window);
  }

  /** Loads `path` (played at `playedAtMs`, in a set) on `deck`, or on the first deck without a
   * track (`null`), the cursor put on its row if it is shown. Whether it was. */
  async load(path: string, deck: number | null, playedAtMs: number | null = null) {
    void this.attempt(() =>
      this.engine.ordered('library_select', { path, playedAtMs, pick: 'only' }),
    );
    const loaded = await this.engine.loadTrack(path, deck);
    if (loaded) this.navigation.loaded();
    return loaded;
  }

  /** What the menu of the tracks at `paths` (`null`: those selected) can do with them. */
  menu(paths: string[] | null): Promise<LibraryMenu> {
    return this.engine.ordered<LibraryMenu>('library_menu', { paths });
  }

  /** Puts the tracks at `paths` (`null`: those selected) at the end of the prepare list. */
  addToPrepare(paths: string[] | null) {
    return this.attempt(() => this.engine.ordered('add_to_prepare', { paths }));
  }

  /** Puts the tracks at `paths` (`null`: those selected) before `before` in the list shown, the
   * prepare list or a crate filled by hand (`null`: at its end), adding them if needed. */
  placeInList(paths: string[] | null, before: string | null) {
    return this.attempt(() => this.engine.ordered('place_in_list', { paths, before }));
  }

  addToCrate(id: number, paths: string[] | null) {
    return this.attempt(() => this.engine.ordered('add_to_crate', { id, paths }));
  }

  /** Takes the tracks at `paths` (`null`: those selected) out of the crate or prepare list shown. */
  remove(paths: string[] | null) {
    return this.attempt(() => this.engine.ordered('remove_from_list', { paths }));
  }

  /** Takes the tracks from elsewhere among `paths` (`null`: those selected) out of the library,
   * once the DJ says so; `menu` says how many and which. The files stay where they are. */
  async removeFromPrisme(paths: string[] | null, menu: LibraryMenu): Promise<void> {
    if (!menu.elsewhere) return;
    const one = menu.elsewhere === 1;
    const yes = await this.confirm.ask({
      title: one
        ? t('Remove “{title}” from Prisme?', { title: menu.first?.title ?? '' })
        : t('Remove these {n} tracks from Prisme?', { n: menu.elsewhere }),
      detail: one
        ? t('It leaves the library. The file stays where it is.')
        : t('They leave the library. The files stay where they are.'),
      confirm: t('Remove'),
      cancel: t('Cancel'),
    });
    if (yes) await this.attempt(() => this.engine.ordered('remove_from_library', { paths }));
  }

  /** Colours the tracks at `paths` (`null`: those selected); `null` takes the colour off. */
  setColor(paths: string[] | null, color: number | null) {
    return this.attempt(() => this.engine.ordered('set_track_color', { paths, color }));
  }

  /** Rates `path` `stars`; the stars it has already take its rating off. */
  rate(path: string, stars: number) {
    return this.attempt(() => this.engine.ordered('rate_track', { path, stars }));
  }

  /** Writes `genre` into the files' tags (`null`: takes it off). */
  setGenre(paths: string[] | null, genre: string | null) {
    return this.attempt(() => this.engine.ordered('set_track_genre', { paths, genre }));
  }

  async loadGenres() {
    this.genres.set(await invoke<string[]>('library_genres'));
  }

  createCrate(name: string) {
    return this.attempt(() => this.engine.ordered('create_crate', { name }));
  }

  /** Creates a smart crate, or changes one (`id`): its rules refused as the backend says. */
  saveSmartCrate(id: number | null, name: string, rules: SmartRules): Promise<void> {
    return id === null
      ? this.engine.ordered('create_smart_crate', { name, rules })
      : this.engine.ordered('update_smart_crate', { id, name, rules });
  }

  renameCrate(id: number, name: string) {
    return this.attempt(() => this.engine.ordered('rename_crate', { id, name }));
  }

  deleteCrate(id: number) {
    return this.attempt(() => this.engine.ordered('delete_crate', { id }));
  }

  deleteSession(id: number) {
    return this.attempt(() => this.engine.ordered('delete_history_session', { id }));
  }

  exportSession(session: HistorySession) {
    return this.attempt(() => this.history.export(session));
  }

  /** Asks where to save the list as an M3U playlist, and writes it. */
  exportList(list: ListRef) {
    return this.attempt(() => this.exports.exportM3u(list));
  }

  /** Makes `path` the main music folder (`null`: the system's), scanned at once, and opens it. */
  async setRoot(path: string | null): Promise<void> {
    const root = await invoke<string>('set_music_folder', { path });
    await this.openFolder(root);
  }

  /** Asks for a folder and adds it to the music folders. */
  async chooseFolder(): Promise<void> {
    const path = await open({ directory: true, title: t('Add a folder') });
    if (typeof path === 'string') await this.addFolder(path);
  }

  /** Adds a folder to the music folders, its tracks analysed, and opens it. */
  async addFolder(path: string): Promise<void> {
    await this.attempt(() => this.joinFolder(path));
  }

  /** Adds a folder to the music folders and opens it; throws what kept it out. */
  async joinFolder(path: string): Promise<void> {
    await invoke('add_music_folder', { path });
    await this.engine.ordered('library_open', { source: { kind: 'folder', path } });
  }

  /** Where a folder to add is looked for first: the phone's storage, its card, its USB drive. */
  storagePlaces(): Promise<StoragePlace[]> {
    return invoke<StoragePlace[]>('storage_places');
  }

  /** Takes a folder out of the music folders, its tracks out of the library, once the DJ
   * says so. The files stay where they are. */
  async removeFolder(folder: MusicFolder): Promise<void> {
    const yes = await this.confirm.ask({
      title: t('Remove {folder} from Prisme?', { folder: folderName(folder) }),
      detail: t('Its tracks leave the library. The files stay where they are.'),
      confirm: t('Remove'),
      cancel: t('Cancel'),
    });
    if (!yes) return;
    await this.attempt(() => invoke('remove_music_folder', { path: folder.path }));
  }

  /** Leaves a folder of the music folders out of the library, and the folders in it: their
   * tracks leave it, the files stay where they are. */
  excludeFolder(path: string) {
    return this.attempt(() => invoke('exclude_folder', { path }));
  }

  /** Takes a folder left out back into the library, its tracks analysed again. */
  includeFolder(path: string) {
    return this.attempt(() => invoke('include_folder', { path }));
  }

  /** The list pinned over the list shown, to build a set in. */
  readonly set = computed(() => this.lists().set);
  /** The track the whole library is ranked against, the last of the set built. */
  readonly suggesting = computed(() => this.view()?.suggesting ?? null, { equal: same });

  /** The whole library ranked by how well each track would follow the end of the set built. */
  suggest() {
    return this.attempt(() => this.engine.ordered('library_suggest'));
  }

  /** Pins `list` over the list shown, or none. */
  pinSet(list: PinnedList | null) {
    return this.attempt(() => this.engine.ordered('pin_set_list', { list }));
  }

  /** Puts `paths` (else the selection) in the list pinned before the track at `before` (`null`:
   * at its end), moving those in it already. */
  placeInSet(paths: string[] | null, before: string | null) {
    return this.attempt(() => this.engine.ordered('place_in_set', { paths, before }));
  }

  removeFromSet(paths: string[]) {
    return this.attempt(() => this.engine.ordered('remove_from_set', { paths }));
  }

  /** The tracks of the library a search for `query` finds, for the list the tracks found go
   * to: where those in it are, and how each would follow its last track. `null` if it failed. */
  async quickAddSearch(query: string): Promise<QuickAdd | null> {
    let found: QuickAdd | null = null;
    await this.attempt(async () => {
      found = await this.engine.ordered<QuickAdd>('quick_add_search', { query });
    });
    return found;
  }

  /** Puts a track found in that list: at its end, or after the track selected in it. */
  quickAdd(path: string, afterCursor: boolean) {
    return this.attempt(() => this.engine.ordered('quick_add', { path, afterCursor }));
  }

  /** Shows a folder in the computer's file manager, or a file selected in its folder. */
  showInFileManager(path: string) {
    return this.attempt(() => invoke('show_in_file_manager', { path }));
  }

  /** The folders in `path`, and how many tracks. */
  listDir(path: string): Promise<DirListing> {
    return invoke<DirListing>('list_dir', { path });
  }

  /** Looks for new or changed files and analyses them, shown as a rescan (see `rescanning`).
   * Whether it started. */
  rescan(): Promise<boolean> {
    return this.attempt(() => invoke('rescan_library'));
  }

  /** The list and the rows sent last, whichever came first: a view told before another is not
   * shown after it. The rows of the same window come again as what they show changes: told,
   * they take the place of those an answer gave (`viewport`). */
  private take(view: LibraryView) {
    const before = this.view();
    if (view.seq >= (before?.seq ?? -1)) {
      // another list shown, its search emptied: what was typed for the one before goes
      if (before && !same(view.source, before.source)) this.typing.set(null);
      this.view.set(view);
    }
    if (view.window.seq >= this.window().seq) this.window.set(view.window);
  }

  /** Runs `action`, its failure shown: whether it went through. */
  private attempt(action: () => Promise<unknown>): Promise<boolean> {
    return attempt(this.error, action);
  }
}

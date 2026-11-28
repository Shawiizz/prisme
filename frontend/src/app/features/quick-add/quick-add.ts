import {
  Component,
  ElementRef,
  afterNextRender,
  afterRenderEffect,
  computed,
  inject,
  signal,
  viewChild,
} from '@angular/core';
import { LibraryService } from '../../core/services/library.service';
import { NavigationService } from '../../core/services/navigation.service';
import { t } from '../../core/i18n/i18n';
import { TPipe } from '../../core/i18n/t.pipe';
import { KeyChip } from '../../shared/key-chip/key-chip';
import { decimal } from '../../shared/time';
import { Dismiss, overlay } from '../../shared/overlay';
import { linkEaseWords, linkWords } from '../../core/set-link';
import type { FoundTrack, QuickAdd as Found } from '../../core/models/backend';

/**
 * Adding tracks to the list a set is built in (Ctrl + Shift + A, the list's button or a
 * controller): a search of the whole library over it, each track found telling how it would
 * follow the list's last one. Enter puts the track at the end of the list and leaves the
 * search open for the next; Shift + Enter right after the track selected in it.
 */
@Component({
  selector: 'app-quick-add',
  templateUrl: './quick-add.html',
  styleUrl: './quick-add.scss',
  imports: [TPipe, Dismiss, KeyChip],
})
export class QuickAdd {
  private readonly navigation = inject(NavigationService);
  private readonly library = inject(LibraryService);

  private readonly input = viewChild.required<ElementRef<HTMLInputElement>>('input');
  private readonly list = viewChild.required<ElementRef<HTMLElement>>('list');
  protected readonly query = signal('');
  protected readonly active = signal(0);
  protected readonly found = signal<Found | null>(null);
  /** How many tracks went into the list since it opened. */
  protected readonly added = signal(0);
  private searchId = 0;

  protected readonly decimal = decimal;
  protected readonly linkWords = linkWords;
  protected readonly linkEaseWords = linkEaseWords;

  /** The list the tracks go to, by its name. */
  protected readonly listName = computed(() => {
    const list = this.found()?.list;
    return !list || list.kind === 'prepare' ? t('Prepare') : list.name;
  });
  protected readonly tracks = computed(() => this.found()?.found ?? []);

  constructor() {
    overlay(
      () => true,
      () => this.close(),
      { back: false },
    );
    afterNextRender(() => this.input().nativeElement.focus());
    afterRenderEffect(() => {
      const index = this.active();
      this.list().nativeElement.querySelector(`[data-index="${index}"]`)?.scrollIntoView({
        block: 'nearest',
      });
    });
    void this.search();
  }

  type(value: string) {
    this.query.set(value);
    this.active.set(0);
    void this.search();
  }

  key(event: KeyboardEvent) {
    const count = this.tracks().length;
    if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
      event.preventDefault();
      if (count)
        this.active.set((this.active() + (event.key === 'ArrowDown' ? 1 : -1) + count) % count);
    } else if (event.key === 'Enter') {
      event.preventDefault();
      const track = this.tracks()[this.active()];
      if (track) void this.add(track, event.shiftKey);
    }
  }

  /** Puts `found` in the list, at its end or after the track selected in it; the search stays,
   * told the track's place. */
  async add(found: FoundTrack, afterSelected = false) {
    if (found.place !== null && !afterSelected) return;
    if (await this.library.quickAdd(found.track.path, afterSelected)) {
      this.added.update((n) => n + 1);
      await this.search();
    }
  }

  close() {
    this.navigation.quickAdd.set(false);
  }

  private async search() {
    const id = ++this.searchId;
    const found = await this.library.quickAddSearch(this.query().trim());
    if (id === this.searchId && found) this.found.set(found);
  }
}

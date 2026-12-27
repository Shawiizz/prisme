import {
  Component,
  ElementRef,
  Injector,
  afterNextRender,
  computed,
  inject,
  signal,
} from '@angular/core';
import { invoke } from '@tauri-apps/api/core';
import { getVersion } from '@tauri-apps/api/app';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { AssignService } from '../../core/assign/assign.service';
import { errorText } from '../../core/errors';
import { language, t } from '../../core/i18n/i18n';
import { KeyboardService } from '../../core/keyboard/keyboard.service';
import { Theme } from '../../core/models/backend';
import { EngineService } from '../../core/services/engine.service';
import { LibraryService } from '../../core/services/library.service';
import { NavigationService } from '../../core/services/navigation.service';
import { PreferencesService } from '../../core/services/preferences.service';
import { ScreensService } from '../../core/services/screens.service';
import { UpdateService } from '../../core/services/update.service';
import { ViewPart, ViewService } from '../../core/services/view.service';
import { WindowService } from '../../core/services/window.service';
import { Dismiss, overlay } from '../../shared/overlay';
import { NoticeService } from '../../shared/notice/notice';

type MenuId = 'file' | 'view' | 'help';
const MENUS: readonly MenuId[] = ['file', 'view', 'help'];

/** A line of a menu the DJ may choose; `stays` keeps the menu open to try the next one. */
interface Item {
  kind: 'item';
  label: string;
  run: () => void;
  /** A box to tick, or a choice among its neighbours. */
  mark?: 'check' | 'radio';
  checked?: boolean;
  keys?: string | null;
  disabled?: boolean;
  stays?: boolean;
}

type Entry = Item | { kind: 'separator' } | { kind: 'heading'; label: string };

interface Menu {
  id: MenuId;
  title: string;
  entries: Entry[];
}

/** How long the pointer may be off a menu it passed over, on its way from the title (ms). */
const LEFT_MS = 250;

const SEPARATOR: Entry = { kind: 'separator' };

function item(label: string, run: () => void): Item {
  return { kind: 'item', label, run };
}

/** Where the website explains Prisme, in the language of the interface. */
const DOCS = { en: '/docs/', fr: '/fr/docs/' } as const;

/**
 * The menus of the title bar, File, View and Help, as a program's menu bar: one opens on a click
 * and stays until the next, the pointer moving over another title then switches to it for as long
 * as it is on it, and the arrows, Enter and Escape work them. Their lines group what the screen has no room for in keys.
 */
@Component({
  selector: 'app-menubar',
  templateUrl: './menubar.html',
  styleUrl: './menubar.scss',
  imports: [Dismiss],
})
export class Menubar {
  private readonly host: HTMLElement = inject(ElementRef).nativeElement;
  private readonly injector = inject(Injector);
  private readonly keyboard = inject(KeyboardService);
  private readonly navigation = inject(NavigationService);
  private readonly library = inject(LibraryService);
  private readonly assign = inject(AssignService);
  private readonly window = inject(WindowService);
  private readonly updates = inject(UpdateService);
  private readonly preferences = inject(PreferencesService);
  private readonly engine = inject(EngineService);
  private readonly notice = inject(NoticeService);
  private readonly view = inject(ViewService);
  private readonly screens = inject(ScreensService);
  private readonly version = signal('');

  protected readonly open = signal<MenuId | null>(null);
  /** The menu open was pressed or reached by the keyboard, not only passed over. */
  private pinned = false;
  private leaving: ReturnType<typeof setTimeout> | undefined;
  /** The title the Tab key reaches. */
  protected readonly reached = signal<MenuId>('file');

  protected readonly menus = computed<Menu[]>(() => [
    { id: 'file', title: t('File'), entries: this.file() },
    { id: 'view', title: t('View'), entries: this.viewEntries() },
    { id: 'help', title: t('Help'), entries: this.help() },
  ]);

  constructor() {
    overlay(
      () => this.open() !== null,
      () => this.open.set(null),
    );
    void getVersion().then(
      (version) => this.version.set(version),
      () => undefined,
    );
  }

  private key(action: string): string | null {
    return this.keyboard.firstKey(action);
  }

  private file(): Entry[] {
    const busy = this.library.progress().running || this.library.rescanning();
    return [
      item(t('Add a music folder…'), () => void this.library.chooseFolder()),
      item(t('Import…'), () => this.navigation.importing.set(true)),
      item(t('Export…'), () => this.navigation.exporting.set(true)),
      { ...item(t('Rescan the library'), () => void this.library.rescan()), disabled: busy },
      SEPARATOR,
      {
        ...item(t('Settings…'), () => this.navigation.openSettings()),
        keys: this.key('general.settings'),
      },
      SEPARATOR,
      item(t('Quit'), () => void getCurrentWindow().close()),
    ];
  }

  private viewEntries(): Entry[] {
    const theme = this.preferences.ui().theme;
    const part = (id: ViewPart, label: string): Item => ({
      ...item(label, () => this.view.toggle(id)),
      mark: 'check',
      checked: this.view.has(id),
      stays: true,
    });
    const choice = (id: Theme, label: string): Item => ({
      ...item(label, () => void this.preferences.set('theme', id)),
      mark: 'radio',
      checked: theme === id,
      stays: true,
    });
    return [
      {
        ...item(t('Decks'), () => this.navigation.showView('whole')),
        mark: 'radio',
        checked: this.navigation.view() === 'whole',
        keys: this.key('general.view'),
      },
      {
        ...item(t('Library'), () => this.navigation.showView('library')),
        mark: 'radio',
        checked: this.navigation.view() === 'library',
        keys: this.key('general.library'),
      },
      SEPARATOR,
      {
        ...item(t('Full screen'), () => void this.window.toggleFullscreen()),
        mark: 'check',
        checked: this.window.fullscreen(),
        keys: this.key('general.fullscreen'),
      },
      {
        ...item(t('Decks on the second screen'), () => void this.screens.toggle()),
        mark: 'check',
        checked: this.screens.open(),
        keys: this.key('general.decks'),
      },
      {
        ...item(t('Command palette'), () => this.navigation.togglePalette()),
        keys: this.key('general.palette'),
      },
      SEPARATOR,
      part('overviews', t('Overviews')),
      part('stems', t('Stems bar')),
      part('pads', t('Pads')),
      part('loops', t('Loop controls')),
      part('mixer', t('Mixer')),
      part('eq', t('Channel EQ')),
      part('side', t('Library panel')),
      SEPARATOR,
      { kind: 'heading', label: t('Theme') },
      choice('system', t('System')),
      choice('dark', t('Dark')),
      choice('light', t('Light')),
      choice('contrast', t('Contrast')),
      SEPARATOR,
      {
        ...item(t('Reset the view'), () => this.view.reset()),
        disabled: this.view.whole(),
        stays: true,
      },
    ];
  }

  private help(): Entry[] {
    return [
      item(t('Documentation'), () => this.browse(DOCS[language()])),
      {
        ...item(t('Keyboard shortcuts'), () => this.navigation.openSettings('shortcuts')),
        keys: this.key('general.help'),
      },
      {
        ...item(t('Assign keys and controls'), () => this.assign.toggle()),
        mark: 'check',
        checked: this.assign.on(),
        keys: this.key('general.assign'),
      },
      item(t('Look for updates'), () => {
        void this.updates.look();
        this.navigation.openSettings('about', 'about.updates');
      }),
      SEPARATOR,
      item(t('About Prisme {version}', { version: this.version() }), () => this.about()),
    ];
  }

  private about() {
    this.notice.show({
      text: t('Prisme {version}', { version: this.version() }),
      actions: [{ label: t('Website'), run: () => this.browse('/') }],
    });
  }

  private browse(path: string) {
    invoke('open_website', { path }).catch((e) => this.engine.error.set(errorText(e)));
  }

  protected choose(entry: Item) {
    if (entry.disabled) return;
    if (!entry.stays) this.open.set(null);
    this.pinned = true;
    entry.run();
  }

  protected toggle(id: MenuId, event: MouseEvent) {
    if (this.open() === id && this.pinned) {
      this.open.set(null);
      return;
    }
    this.show(id, event.detail === 0);
  }

  /** The pointer reached a title while a menu is open: that one opens. */
  protected hover(id: MenuId) {
    this.back();
    if (this.open() === null || this.open() === id) return;
    this.show(id, false);
    this.pinned = false;
  }

  /** The pointer left the menus: one it only passed over closes. */
  protected left() {
    clearTimeout(this.leaving);
    if (!this.pinned) this.leaving = setTimeout(() => this.open.set(null), LEFT_MS);
  }

  /** The pointer is on the menus again. */
  protected back() {
    clearTimeout(this.leaving);
  }

  private show(id: MenuId, focusFirst: boolean) {
    this.back();
    this.pinned = true;
    this.open.set(id);
    this.reached.set(id);
    if (focusFirst) afterNextRender(() => this.items()[0]?.focus(), { injector: this.injector });
  }

  private items(): HTMLElement[] {
    return Array.from(
      this.host.querySelectorAll<HTMLElement>('.drop [role^="menuitem"]:not(:disabled)'),
    );
  }

  private title(id: MenuId): HTMLElement | null {
    return this.host.querySelector<HTMLElement>(`[data-menu="${id}"] > .title`);
  }

  protected keydown(event: KeyboardEvent) {
    const target = event.target as HTMLElement;
    const current = (target.closest<HTMLElement>('[data-menu]')?.dataset['menu'] ??
      this.open() ??
      this.reached()) as MenuId;
    const open = this.open();
    switch (event.key) {
      case 'ArrowLeft':
      case 'ArrowRight': {
        const step = event.key === 'ArrowRight' ? 1 : -1;
        const next = MENUS[(MENUS.indexOf(current) + step + MENUS.length) % MENUS.length];
        if (open) this.show(next, true);
        else this.title(next)?.focus();
        this.reached.set(next);
        break;
      }
      case 'ArrowDown':
      case 'ArrowUp': {
        const items = this.items();
        if (!open) {
          this.show(current, false);
          afterNextRender(
            () => {
              const shown = this.items();
              (event.key === 'ArrowDown' ? shown[0] : shown.at(-1))?.focus();
            },
            { injector: this.injector },
          );
          break;
        }
        const at = items.indexOf(target);
        const step = event.key === 'ArrowDown' ? 1 : -1;
        const next =
          at < 0 ? (step > 0 ? 0 : items.length - 1) : (at + step + items.length) % items.length;
        items[next]?.focus();
        break;
      }
      case 'Home':
      case 'End':
        if (!open) return;
        (event.key === 'Home' ? this.items()[0] : this.items().at(-1))?.focus();
        break;
      case 'Tab':
        this.open.set(null);
        return;
      default:
        return;
    }
    event.preventDefault();
  }
}

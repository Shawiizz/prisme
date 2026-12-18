import { TestBed } from '@angular/core/testing';
import { clearMocks, mockConvertFileSrc } from '@tauri-apps/api/mocks';
import { mockBackend } from '../../core/backend-mock';
import { EngineService } from '../../core/services/engine.service';
import { NavigationService } from '../../core/services/navigation.service';
import type { ControlState } from '../../core/models/engine';
import type { QuickAdd as QuickAddView, QuickAddRow } from '../../core/models/backend';
import { QuickAdd } from './quick-add';

const row = (title: string, extra: Partial<QuickAddRow> = {}): QuickAddRow => ({
  path: `C:/Music/${title}.mp3`,
  title,
  artist: null,
  bpm: null,
  key: null,
  durationS: 0,
  selected: false,
  added: false,
  fits: false,
  pitch: null,
  reachable: false,
  ...extra,
});

const view = (rows: QuickAddRow[], extra: Partial<QuickAddView> = {}): QuickAddView => ({
  target: { kind: 'prepare' },
  source: { kind: 'collection' },
  search: '',
  count: rows.length,
  picked: rows.filter((r) => r.selected).length,
  listed: 0,
  first: 0,
  rows,
  ...extra,
});

describe('QuickAdd', () => {
  beforeEach(() => {
    mockConvertFileSrc('windows');
    TestBed.inject(EngineService).controls.set({
      folders: { folders: [], excluded: [] },
      lists: { crates: [], sessions: [], prepare: 0, next: null, elsewhere: 0 },
      preview: { track: null, opening: null },
    } as unknown as ControlState);
    vi.stubGlobal(
      'ResizeObserver',
      class {
        observe() {}
        unobserve() {}
        disconnect() {}
      },
    );
  });
  afterEach(() => {
    vi.unstubAllGlobals();
    clearMocks();
  });

  /** The pop-up over a backend that answers each command with `answer`, the commands it was
   * sent kept in `calls`. */
  async function shown(
    rows: QuickAddRow[],
    answer: (command: string, args: Record<string, unknown>) => unknown = () => view(rows),
  ) {
    const calls: [string, Record<string, unknown>][] = [];
    mockBackend((command, args) => {
      calls.push([command, args]);
      return answer(command, args);
    });
    const fixture = TestBed.createComponent(QuickAdd);
    const flush = async () => {
      fixture.detectChanges();
      await new Promise((done) => setTimeout(done, 20));
      fixture.detectChanges();
    };
    await flush();
    const root = fixture.nativeElement as HTMLElement;
    const sent = (command: string) =>
      calls.filter(([c]) => c === command).map(([, { reply: _, ...args }]) => args);
    const rowsOf = () => [...root.querySelectorAll<HTMLElement>('.row')];
    const key = (init: KeyboardEventInit) => {
      root
        .querySelector('.quick')!
        .dispatchEvent(new KeyboardEvent('keydown', { bubbles: true, cancelable: true, ...init }));
      return flush();
    };
    return { fixture, root, sent, rowsOf, flush, key };
  }

  it('opens on the rows the backend gives, the tracks in the list dimmed and ticked', async () => {
    const { rowsOf } = await shown([row('Alpha'), row('Bravo', { added: true })]);
    const [alpha, bravo] = rowsOf();
    expect(alpha.textContent).toContain('Alpha');
    expect(alpha.classList).not.toContain('added');
    expect(bravo.classList).toContain('added');
    expect(bravo.getAttribute('aria-disabled')).toBe('true');
  });

  it('picks a row on a click, a range on a Shift click, and nothing on a track in the list', async () => {
    const { rowsOf, sent, flush } = await shown([
      row('Alpha'),
      row('Bravo'),
      row('Charlie', { added: true }),
    ]);
    rowsOf()[1].click();
    rowsOf()[0].dispatchEvent(new MouseEvent('click', { bubbles: true, shiftKey: true }));
    rowsOf()[2].click();
    await flush();
    expect(sent('quick_add_pick')).toEqual([
      { at: 1, how: 'toggle' },
      { at: 0, how: 'range' },
    ]);
  });

  it('adds a track at once on a double click, and not one already in the list', async () => {
    const { rowsOf, sent, flush } = await shown([row('Alpha'), row('Bravo', { added: true })]);
    rowsOf()[0].dispatchEvent(new MouseEvent('dblclick', { bubbles: true }));
    rowsOf()[1].dispatchEvent(new MouseEvent('dblclick', { bubbles: true }));
    await flush();
    expect(sent('quick_add_add')).toEqual([{ at: 0 }]);
  });

  it('adds the tracks picked with the key, naming how many, and stays open with what it did', async () => {
    const picked = [row('Alpha', { selected: true }), row('Bravo', { selected: true })];
    const { root, sent, flush } = await shown(picked, (command) =>
      command === 'quick_add_add'
        ? { added: 2, quickAdd: view(picked.map((r) => ({ ...r, selected: false, added: true }))) }
        : view(picked),
    );
    const add = root.querySelector<HTMLButtonElement>('.pr-btn--light')!;
    expect(add.disabled).toBe(false);
    expect(add.textContent).toContain('2');
    add.click();
    await flush();
    expect(sent('quick_add_add')).toEqual([{ at: null }]);
    expect(root.querySelector('.status')?.textContent).toContain('2');
    expect(root.querySelector('.quick')).not.toBeNull();
    expect(root.querySelector<HTMLButtonElement>('.pr-btn--light')!.disabled).toBe(true);
  });

  it('keeps the add key out of reach while nothing is picked', async () => {
    const { root } = await shown([row('Alpha')]);
    expect(root.querySelector<HTMLButtonElement>('.pr-btn--light')!.disabled).toBe(true);
  });

  it('moves with the arrows, picks with Space and adds with Enter: the row it is on if none is picked', async () => {
    const { key, sent } = await shown([row('Alpha'), row('Bravo'), row('Charlie')]);
    await key({ key: 'ArrowDown' });
    await key({ key: 'ArrowDown' });
    await key({ key: ' ' });
    expect(sent('quick_add_pick')).toEqual([{ at: 2, how: 'toggle' }]);
    await key({ key: 'ArrowUp' });
    await key({ key: 'Enter' });
    expect(sent('quick_add_add')).toEqual([{ at: 1 }]);
  });

  it('picks every row shown on Ctrl + A, and sends the typing to the search', async () => {
    const { root, key, sent } = await shown([row('Alpha')]);
    await key({ key: 'a', ctrlKey: true });
    expect(sent('quick_add_pick_all')).toHaveLength(1);
    root.querySelector<HTMLElement>('.table')!.focus();
    await key({ key: 'b' });
    expect(document.activeElement).toBe(root.querySelector('input'));
  });

  it('searches as it is typed, and shows the list chosen with nothing searched', async () => {
    const { root, sent, flush } = await shown([row('Alpha')]);
    const input = root.querySelector<HTMLInputElement>('input')!;
    input.value = 'char';
    input.dispatchEvent(new Event('input'));
    await flush();
    expect(sent('quick_add_search')).toEqual([{ text: 'char' }]);
    root.querySelectorAll<HTMLElement>('.sources .item')[1].click();
    await flush();
    expect(sent('quick_add_show')).toEqual([{ source: { kind: 'prepare' } }]);
    expect(input.value).toBe('');
  });

  it('leaves the room of the rows not drawn above and under those it has', async () => {
    const rows = Array.from({ length: 30 }, (_, i) => row(`Track ${i}`));
    const { root } = await shown(rows, () => view(rows, { first: 10, count: 100 }));
    const spacers = [...root.querySelectorAll<HTMLElement>('.table > div:not(.row)')];
    expect(spacers.map((spacer) => spacer.style.height)).toEqual(['330px', '1980px']);
  });

  it('says the list the tracks go to', async () => {
    const rows = [row('Alpha')];
    const { root } = await shown(rows, () =>
      view(rows, { target: { kind: 'crate', id: 3, name: 'Warm-up' } }),
    );
    expect(root.querySelector('.to b')?.textContent).toBe('Warm-up');
  });

  it('closes with Done', async () => {
    const { root, fixture } = await shown([row('Alpha')]);
    const navigation = TestBed.inject(NavigationService);
    navigation.quickAdd.set(true);
    root.querySelector<HTMLButtonElement>('.pr-dialog__foot .pr-btn:not(.pr-btn--light)')!.click();
    fixture.detectChanges();
    expect(navigation.quickAdd()).toBe(false);
  });
});

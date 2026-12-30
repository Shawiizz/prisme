import { TestBed } from '@angular/core/testing';
import { clearMocks } from '@tauri-apps/api/mocks';
import { mockBackend } from '../backend-mock';
import { LibraryService, cursorMoved } from './library.service';
import { EngineService } from './engine.service';
import { NavigationService } from './navigation.service';
import type { EngineStatus, LibraryView, LibraryWindow, TrackInfo } from '../models/backend';

const window = (seq: number, first: number): LibraryWindow => ({ seq, first, rows: [] });

const view = (seq: number, filter: string): LibraryView => ({
  seq,
  source: { kind: 'prepare' },
  folder: null,
  scope: 'list',
  filter,
  sort: { column: 'order', descending: false },
  ordered: true,
  reorderable: true,
  count: 0,
  cursor: null,
  cursorMoves: 0,
  listed: 0,
  selected: 0,
  focus: 'tracks',
  pointed: { kind: 'prepare' },
  reference: 0,
  window: window(seq, 0),
});

describe('LibraryService', () => {
  afterEach(() => clearMocks());

  it('shows the list and the rows the backend told last, whichever answer comes first', async () => {
    const answers: Record<string, unknown> = {
      library_filter: view(4, 'deep'),
      library_viewport: window(3, 40),
    };
    mockBackend((command) => answers[command]);
    const library = TestBed.inject(LibraryService);
    await library.setFilter('deep');
    expect(library.view()?.filter).toBe('deep');
    await library.viewport(40, 30);
    // a window asked for before the search: left aside
    expect(library.window().seq).toBe(4);
    answers['library_viewport'] = window(5, 40);
    await library.viewport(40, 30);
    expect(library.window().first).toBe(40);
  });

  it('asks for each window on a clock, and keeps rows told since over an answer as old', async () => {
    const asked: number[] = [];
    mockBackend((command, args) => {
      if (command === 'library_viewport') asked.push((args as { asked: number }).asked);
      return window(7, 40);
    });
    const library = TestBed.inject(LibraryService);
    await library.viewport(40, 30);
    await library.viewport(80, 30);
    expect(asked[1]).toBeGreaterThanOrEqual(asked[0]);
    const told = { ...window(7, 40), rows: [{ path: 'told' } as never] };
    library['take']({ ...view(7, ''), window: told });
    await library.viewport(40, 30);
    expect(library.window()).toBe(told);
  });

  it('tells the rows on the screen once the list and the cursor rest', async () => {
    vi.useFakeTimers();
    const told: unknown[] = [];
    mockBackend((command, args) => {
      if (command === 'library_sight') told.push(args);
    });
    const library = TestBed.inject(LibraryService);
    library['take']({ ...view(1, ''), cursorMoves: 4 });
    library.sight(10, 30);
    library.sight(12, 32);
    expect(told).toEqual([]);
    vi.runAllTimers();
    expect(told).toEqual([{ first: 12, count: 20, cursorMoves: 4 }]);
    vi.useRealTimers();
  });

  it('puts the cursor on the row it loads', async () => {
    const calls: [string, unknown][] = [];
    mockBackend((command, args) => {
      calls.push([command, args]);
      return null;
    });
    await TestBed.inject(LibraryService).load('/a.flac', 1, 7);
    const select = calls.find(([command]) => command === 'library_select');
    expect(select?.[1]).toMatchObject({ path: '/a.flac', playedAtMs: 7, pick: 'only' });
    expect(calls.map(([command]) => command)).toContain('load_track');
  });

  describe('loading without a deck', () => {
    /** The decks told by a word each: `-` empty, `s` stopped, `p` playing; the commands sent. */
    function decks(word: string) {
      const sent: [string, Record<string, unknown>][] = [];
      mockBackend((command, args) => {
        sent.push([command, args]);
        return null;
      });
      const engine = TestBed.inject(EngineService);
      engine.status.set({
        decks: [...word].map((state) => ({ plays: state === 'p' })),
      } as unknown as EngineStatus);
      engine.tracks.set([...word].map((state) => (state === '-' ? null : ({} as TrackInfo))));
      return () => sent.filter(([command]) => command === 'load_track');
    }

    it('loads on the deck found, without asking', async () => {
      const sent = decks('ps');
      const library = TestBed.inject(LibraryService);
      expect(await library.load('/a.flac', null)).toBe(true);
      expect(sent()).toHaveLength(1);
      expect(sent()[0][1]).toMatchObject({ path: '/a.flac', deck: 1, confirmed: false });
      expect(TestBed.inject(NavigationService).deckChoice()).toBeNull();
    });

    it('asks the DJ which deck when several could take it', async () => {
      const sent = decks('ss');
      const library = TestBed.inject(LibraryService);
      expect(await library.load('/a.flac', null, 9)).toBe(false);
      expect(sent()).toEqual([]);
      expect(TestBed.inject(NavigationService).deckChoice()).toEqual({
        path: '/a.flac',
        playedAtMs: 9,
      });
    });
  });

  it('forgets what was typed once another list is shown', async () => {
    mockBackend((command) => (command === 'library_filter' ? view(1, 'de') : null));
    const library = TestBed.inject(LibraryService);
    await library.setFilter('dee');
    library['take']({ ...view(2, ''), source: { kind: 'crate', id: 3 } });
    expect(library.filter()).toBe('');
  });

  it('shows what is typed while the search has the focus, then the search applied', async () => {
    mockBackend((command, args) =>
      command === 'library_filter' ? view(1, (args as { text: string }).text.slice(0, 2)) : null,
    );
    const library = TestBed.inject(LibraryService);
    await library.setFilter('dee');
    expect(library.filter()).toBe('dee');
    library.endTyping();
    expect(library.filter()).toBe('de');
  });
});

describe('cursorMoved', () => {
  const at = (cursor: number, cursorMoves: number, listed = 1): LibraryView => ({
    ...view(1, ''),
    count: 40,
    cursor,
    cursorMoves,
    listed,
  });

  it('follows the cursor going to another row, not its row moving', () => {
    expect(cursorMoved(at(3, 1), at(4, 2))).toBe(true);
    expect(cursorMoved(at(3, 1), at(9, 1))).toBe(false);
  });

  it('leaves a list searched or opened again alone', () => {
    expect(cursorMoved(at(3, 1), at(0, 2, 2))).toBe(false);
    expect(cursorMoved(null, at(0, 2))).toBe(false);
  });
});

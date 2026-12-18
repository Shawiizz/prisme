import { ComponentFixture, TestBed } from '@angular/core/testing';
import { clearMocks, mockConvertFileSrc } from '@tauri-apps/api/mocks';
import { mockBackend } from '../../../core/backend-mock';
import { EngineService } from '../../../core/services/engine.service';
import { NavigationService } from '../../../core/services/navigation.service';
import type { DeckStatus, EngineStatus, TrackInfo } from '../../../core/models/backend';
import { DeckChooser } from './deck-chooser';

const WORD = /^[sp-]+$/;

describe('DeckChooser', () => {
  let loads: Record<string, unknown>[];
  let fixture: ComponentFixture<DeckChooser>;

  beforeEach(() => {
    mockConvertFileSrc('windows');
    loads = [];
    mockBackend((command, args) => {
      if (command === 'load_track') {
        const { reply: _, ...sent } = args;
        loads.push(sent);
      }
      return null;
    });
  });
  afterEach(() => clearMocks());

  /** The chooser over decks told by a word each: `-` empty, `s` stopped, `p` playing. */
  async function open(word: string) {
    expect(word).toMatch(WORD);
    const engine = TestBed.inject(EngineService);
    const states = [...word];
    engine.status.set({
      decks: states.map((state) => ({ plays: state === 'p' }) as DeckStatus),
    } as EngineStatus);
    engine.tracks.set(
      states.map((state, deck) =>
        state === '-'
          ? null
          : ({
              path: `/deck${deck}.flac`,
              title: `Title ${deck}`,
              artist: `Artist ${deck}`,
            } as TrackInfo),
      ),
    );
    TestBed.inject(NavigationService).deckChoice.set({ path: '/new.flac', playedAtMs: 5 });
    fixture = TestBed.createComponent(DeckChooser);
    await settle();
  }
  const settle = async () => {
    fixture.detectChanges();
    await new Promise((done) => setTimeout(done, 10));
    fixture.detectChanges();
  };
  const root = () => fixture.nativeElement as HTMLElement;
  const tiles = () => [...root().querySelectorAll<HTMLElement>('.tile')];
  const active = () => tiles().findIndex((tile) => tile.classList.contains('is-active'));
  const press = async (key: string) => {
    root()
      .querySelector('.tiles')!
      .dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true }));
    await settle();
  };

  it('shows a tile per deck with its letter, its track and its state', async () => {
    await open('sp-');
    const [a, b, c] = tiles();
    expect(a.textContent).toContain('A');
    expect(a.textContent).toContain('Title 0');
    expect(a.textContent).toContain('Artist 0');
    expect(a.textContent).toContain('Stopped');
    expect(b.textContent).toContain('Playing');
    expect(c.textContent).toContain('Empty');
    expect(tiles()).toHaveLength(3);
  });

  it('marks the decks that play with a "!", and only them', async () => {
    await open('pspp');
    expect(tiles().map((tile) => !!tile.querySelector('.warn'))).toEqual([true, false, true, true]);
    expect(tiles().map((tile) => tile.classList.contains('plays'))).toEqual([
      true,
      false,
      true,
      true,
    ]);
  });

  it('starts on the first stopped deck, deck A if none stops', async () => {
    await open('ps');
    expect(active()).toBe(1);
    expect(root().querySelector('.tiles')?.getAttribute('aria-activedescendant')).toBe(
      'deck-choice-1',
    );
    fixture.destroy();
    await open('pp');
    expect(active()).toBe(0);
  });

  it('moves with the arrow keys and stops at the ends', async () => {
    await open('ssss');
    await press('ArrowRight');
    expect(active()).toBe(1);
    await press('ArrowRight');
    await press('ArrowRight');
    await press('ArrowRight');
    expect(active()).toBe(3);
    await press('ArrowLeft');
    expect(active()).toBe(2);
  });

  it('moves a row at a time with the up and down keys', async () => {
    await open('ssss');
    root().querySelector<HTMLElement>('.tiles')!.style.gridTemplateColumns = '100px 100px';
    await press('ArrowDown');
    expect(active()).toBe(2);
    await press('ArrowDown');
    expect(active()).toBe(2);
    await press('ArrowRight');
    await press('ArrowUp');
    expect(active()).toBe(1);
  });

  it('loads where the keys are on Enter, as chosen knowingly, and closes', async () => {
    await open('ps');
    await press('ArrowLeft');
    await press('Enter');
    expect(loads).toEqual([{ path: '/new.flac', deck: 0, confirmed: true }]);
    expect(TestBed.inject(NavigationService).deckChoice()).toBeNull();
  });

  it('loads on the deck of the letter pressed, whichever is chosen', async () => {
    await open('ssss');
    await press('c');
    expect(loads).toEqual([{ path: '/new.flac', deck: 2, confirmed: true }]);
  });

  it('leaves a letter without a deck alone', async () => {
    await open('ss');
    await press('d');
    expect(loads).toEqual([]);
    expect(TestBed.inject(NavigationService).deckChoice()).not.toBeNull();
  });

  it('loads on the tile clicked', async () => {
    await open('pp');
    tiles()[1].click();
    await settle();
    expect(loads).toEqual([{ path: '/new.flac', deck: 1, confirmed: true }]);
    expect(TestBed.inject(NavigationService).deckChoice()).toBeNull();
  });

  it('closes on Escape without loading', async () => {
    await open('ss');
    document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
    await settle();
    expect(loads).toEqual([]);
    expect(TestBed.inject(NavigationService).deckChoice()).toBeNull();
  });
});

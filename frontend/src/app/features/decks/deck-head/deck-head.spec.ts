import { TestBed } from '@angular/core/testing';
import { clearMocks, mockConvertFileSrc, mockIPC } from '@tauri-apps/api/mocks';
import { EngineService } from '../../../core/services/engine.service';
import { DeckHead } from './deck-head';
import type {
  DeckSettings,
  DeckStatus,
  EngineStatus,
  MusicalKey,
  SyncKey,
  TrackInfo,
} from '../../../core/models/backend';

describe('DeckHead', () => {
  beforeEach(() => {
    mockIPC(() => undefined);
    mockConvertFileSrc('linux');
  });
  afterEach(() => clearMocks());

  const key = { camelot: '7A', minor: true } as MusicalKey;

  function shown(status: Partial<DeckStatus> = {}, track: Partial<TrackInfo> | null = {}) {
    const engine = TestBed.inject(EngineService);
    engine.decks.set([{ mute: false } as DeckSettings]);
    engine.tracks.set([
      track &&
        ({
          path: '/a.mp3',
          title: 'Glass',
          artist: 'Lumen',
          key,
          keyShift: 0,
          ...track,
        } as TrackInfo),
    ]);
    engine.status.set({
      decks: [
        {
          positionS: 59.6,
          remainingS: 127.2,
          bpm: 124,
          heardKey: key,
          ending: 'off',
          canSyncKey: true,
          sync: { state: 'off', leader: false, key: 'lock' satisfies SyncKey },
          ...status,
        } as DeckStatus,
      ],
    } as EngineStatus);
    const fixture = TestBed.createComponent(DeckHead);
    fixture.componentRef.setInput('deck', 0);
    fixture.detectChanges();
    const element = fixture.nativeElement as HTMLElement;
    const button = (text: string) =>
      [...element.querySelectorAll('button')].find((b) =>
        (b.textContent?.trim() || b.getAttribute('aria-label') || '').startsWith(text),
      )!;
    return { engine, element, button };
  }

  it('tells who the deck is and how much of it is left', () => {
    const { element } = shown();
    expect(element.querySelector('.letter')?.textContent).toBe('A');
    expect(element.querySelector('.title')?.textContent).toBe('Glass');
    expect(element.querySelector('.artist')?.textContent).toBe('Lumen');
    expect(element.querySelector('.bpm')?.textContent).toBe('124.00');
    expect(element.querySelector('.time .pr-readout__value')?.textContent).toBe('−2:07.2');
    expect(element.querySelector('.time small')?.textContent).toBe('0:59.6');
  });

  it('turns the time amber, then red, near the end of the track', () => {
    expect(shown({ ending: 'on' }).element.querySelector('.time.pr-readout--warn')).not.toBeNull();
    TestBed.resetTestingModule();
    const soon = shown({ ending: 'soon' });
    expect(soon.element.querySelector('.time.pr-readout--alert')).not.toBeNull();
  });

  it('says there is no track, and takes no key', () => {
    const { element, button } = shown({ canSyncKey: false }, null);
    expect(element.querySelector('.title')?.textContent).toContain('No track loaded');
    expect(
      [button('KEY SYNC'), button('MASTER'), button('Key down')].map((b) => b.disabled),
    ).toEqual([true, true, true]);
  });

  it('moves the key a semitone, back, or onto the other deck', () => {
    const { engine, element, button } = shown({}, { keyShift: -2 });
    const press = vi.spyOn(engine, 'press').mockResolvedValue(true);
    expect(element.querySelector('.now')?.textContent?.replace(/\s+/g, ' ').trim()).toBe('7A −2');
    button('Key down').click();
    button('Key up').click();
    button('7A').click();
    button('KEY SYNC').click();
    expect(press.mock.calls).toEqual([
      [0, 'key.down'],
      [0, 'key.up'],
      [0, 'key.reset'],
      [0, 'key.sync'],
    ]);
  });

  it('presses sync and the lead, the lead outlined while it holds', () => {
    const { engine, button } = shown({ sync: { state: 'locked', leader: true, key: 'lock' } });
    const press = vi.spyOn(engine, 'press').mockResolvedValue(true);
    button('SYNC').click();
    button('MASTER').click();
    expect(press.mock.calls).toEqual([
      [0, 'sync'],
      [0, 'sync', false],
      [0, 'sync.leader'],
    ]);
    expect(button('SYNC').classList).toContain('is-on');
    expect(button('MASTER').getAttribute('aria-pressed')).toBe('true');
  });

  it('opens the grid and key editor from its tempo and key', () => {
    const { element, button } = shown();
    button('124').click();
    TestBed.tick();
    expect(element.querySelector('app-grid-editor')).not.toBeNull();
  });
});

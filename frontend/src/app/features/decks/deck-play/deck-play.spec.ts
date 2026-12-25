import { TestBed } from '@angular/core/testing';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { EngineService } from '../../../core/services/engine.service';
import { DeckPlay, ringStep } from './deck-play';
import type { ControlState } from '../../../core/models/engine';
import type { DeckSettings, DeckStatus, EngineStatus } from '../../../core/models/backend';

describe('DeckPlay', () => {
  beforeEach(() => mockIPC(() => undefined));
  afterEach(() => clearMocks());

  function shown(settings: Partial<DeckSettings> = {}, status: Partial<DeckStatus> = {}) {
    const engine = TestBed.inject(EngineService);
    engine.controls.set({ quantize: true } as ControlState);
    engine.decks.set([
      {
        sizeBeats: 4,
        keyLock: true,
        vinylEnabled: false,
        tempoRange: 0.08,
        records: false,
        ...settings,
      } as DeckSettings,
    ]);
    engine.status.set({
      decks: [
        {
          playing: false,
          canMove: true,
          rate: 0.985,
          bpm: 124,
          durationS: 200,
          lights: { cue: 'off' },
          looping: { active: false, loopInS: null },
          slipMode: false,
          ...status,
        } as DeckStatus,
      ],
    } as EngineStatus);
    const fixture = TestBed.createComponent(DeckPlay);
    fixture.componentRef.setInput('deck', 0);
    fixture.detectChanges();
    const element = fixture.nativeElement as HTMLElement;
    const key = (text: string) =>
      [...element.querySelectorAll('button')].find((b) => b.textContent?.trim() === text)!;
    return { engine, element, key, fixture };
  }

  it('reads the size of the loop, the tempo and the pitch with its range', () => {
    const { element } = shown();
    expect(element.querySelector('.size')?.textContent?.trim()).toBe('4');
    expect(element.querySelector('.bpm')?.textContent?.replace(/\s/g, '')).toBe('124.00');
    expect(element.querySelector('.pitch')?.textContent?.replace(/\s/g, '')).toBe('−1.5%±8');
    expect(element.querySelector('.platter')?.getAttribute('aria-label')).toContain('124.00');
  });

  it('hits CUE and PLAY, and gives them to a record that drives the deck', () => {
    const { engine, element, key } = shown();
    const press = vi.spyOn(engine, 'press').mockResolvedValue(true);
    key('CUE').click();
    expect(press.mock.calls).toEqual([
      [0, 'cue'],
      [0, 'cue', false],
    ]);
    expect(element.querySelectorAll('.ring').length).toBe(2);

    TestBed.resetTestingModule();
    expect(shown({ vinylEnabled: true }).element.querySelectorAll('.ring').length).toBe(0);
  });

  it('slows the deck down and speeds it up by the arrows under the platter, but a record', () => {
    const { engine, element } = shown();
    const press = vi.spyOn(engine, 'press').mockResolvedValue(true);
    const arrows = element.querySelectorAll<HTMLElement>('app-push-keys button');
    expect([...arrows].map((a) => a.getAttribute('aria-label'))).toEqual([
      'Slower and slower while held, then backwards',
      'Faster and faster while held',
    ]);
    arrows[1].click();
    expect(press.mock.calls).toEqual([
      [0, 'push.faster'],
      [0, 'push.faster', false],
    ]);

    TestBed.resetTestingModule();
    expect(shown({ vinylEnabled: true }).element.querySelector('app-push-keys')).toBeNull();
  });

  it('shows PLAY as a pause while the deck plays', () => {
    const { element } = shown({}, { playing: true });
    const play = element.querySelectorAll('.ring')[1];
    expect(play.getAttribute('aria-label')).toBe('PAUSE');
    expect(play.classList).toContain('is-on');
    expect(play.querySelectorAll('rect').length).toBe(2);
  });

  it('sets loops, slip, quantize and key lock from its keys', () => {
    const { engine, key } = shown();
    const press = vi.spyOn(engine, 'press').mockResolvedValue(true);
    const turn = vi.spyOn(engine, 'turn').mockResolvedValue(true);
    const lock = vi.spyOn(engine, 'setKeyLock').mockResolvedValue(true);
    key('AU').click();
    key('MA').click();
    key('SLIP').click();
    key('Q').click();
    key('MT').click();
    expect(press.mock.calls).toEqual([
      [0, 'loop.size'],
      [0, 'loop.in'],
    ]);
    expect(turn.mock.calls).toEqual([
      ['deck1.slip', true],
      ['general.quantize', false],
    ]);
    expect(lock).toHaveBeenCalledWith(0, false);
  });

  it('keeps the loop keys still on a track that cannot move', () => {
    const { key } = shown({}, { canMove: false });
    expect([key('AU'), key('MA'), key('SLIP')].map((k) => k.disabled)).toEqual([true, true, true]);
  });

  it('chooses who drives the deck where records are offered', () => {
    const { engine, element } = shown({ records: true });
    const mode = vi.spyOn(engine, 'setDeckMode').mockResolvedValue(true);
    const select = element.querySelector('select')!;
    select.value = 'relative';
    select.dispatchEvent(new Event('change'));
    expect(mode).toHaveBeenCalledWith(0, 'relative');
  });
});

describe('ringStep', () => {
  it('keeps the ends of the ring', () => {
    expect(ringStep(0)).toBe(0);
    expect(ringStep(1)).toBe(1);
  });

  it('draws a track as many times as the ring has steps, not as often as it is asked', () => {
    const asked = Array.from({ length: 100_000 }, (_, i) => i / 100_000);
    expect(new Set(asked.map(ringStep)).size).toBeLessThanOrEqual(2049);
  });

  it('is never further from the position than a step', () => {
    for (const played of [0.0003, 0.1234, 0.5, 0.987]) {
      expect(Math.abs(ringStep(played) - played)).toBeLessThan(1 / 2048);
    }
  });
});

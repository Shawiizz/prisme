import { TestBed } from '@angular/core/testing';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { EngineService } from '../../../core/services/engine.service';
import { DeckPitch } from './deck-pitch';
import type {
  DeckSettings,
  DeckStatus,
  EngineStatus,
  TempoFader,
} from '../../../core/models/backend';

describe('DeckPitch', () => {
  beforeEach(() => mockIPC(() => undefined));
  afterEach(() => {
    clearMocks();
    vi.restoreAllMocks();
  });

  /** The fader of deck A with its tempo as the backend shows it, what the backend is asked to
   * perform. */
  function shown(tempo: Partial<TempoFader> = {}, tempoFaderApart: number | null = null) {
    const engine = TestBed.inject(EngineService);
    engine.decks.set([{ tempoRange: 0.08, vinylEnabled: false } as DeckSettings]);
    engine.status.set({
      decks: [
        {
          tempo: {
            held: false,
            ratio: 1,
            position: 0.5,
            matching: null,
            matchingAt: null,
            ...tempo,
          },
          tempoFaderApart,
        } as DeckStatus,
      ],
    } as EngineStatus);
    const performed: [string, number][] = [];
    const record = async (target: string, value: number) => {
      performed.push([target, value]);
      return true;
    };
    vi.spyOn(engine, 'perform').mockImplementation(record);
    vi.spyOn(engine, 'move').mockImplementation(record);
    const fixture = TestBed.createComponent(DeckPitch);
    fixture.componentRef.setInput('deck', 0);
    fixture.detectChanges();
    const element = fixture.nativeElement as HTMLElement;
    const fader = element.querySelector<HTMLElement>('app-fader')!;
    const press = (key: string, shiftKey = false) =>
      fader.dispatchEvent(new KeyboardEvent('keydown', { key, shiftKey }));
    return { element, fader, performed, press };
  }

  it('puts the cap at the top for the slowest tempo, as a turntable has it', () => {
    expect(shown({ position: 0 }).fader.style.getPropertyValue('--at')).toBe('1');
    expect(shown({ position: 1 }).fader.style.getPropertyValue('--at')).toBe('0');
    expect(shown({ position: 0.25 }).fader.style.getPropertyValue('--at')).toBe('0.75');
  });

  it('speeds up the deck with the cap going down, slows it down going up', () => {
    const { press, performed } = shown({ position: 0.5 });
    press('ArrowDown');
    expect(performed).toEqual([['deck1.pitch', 0.51]]);
    press('ArrowUp');
    press('ArrowUp');
    expect(performed[2][1]).toBeCloseTo(0.49);
  });

  it('steps four times finer with Shift', () => {
    const { press, performed } = shown({ position: 0.5 });
    press('ArrowDown', true);
    expect(performed).toEqual([['deck1.pitch', 0.5025]]);
  });

  it('goes back to the track’s tempo with a double click', () => {
    const { fader, performed } = shown({ position: 0.8 });
    fader.dispatchEvent(new MouseEvent('dblclick'));
    expect(performed).toEqual([['deck1.pitch', 0.5]]);
  });

  it('leaves the tempo alone while a record or the sync holds it', () => {
    const { fader, performed, press } = shown({ held: true, position: 0.3 });
    press('ArrowDown');
    fader.dispatchEvent(new MouseEvent('dblclick'));
    expect(fader.getAttribute('aria-disabled')).toBe('true');
    expect(fader.style.getPropertyValue('--at')).toBe('0.7');
    expect(performed).toEqual([]);
  });

  it('shows where the controller’s fader stands and the way to the tempo, until it is there', () => {
    const mark = (at: number | null) =>
      shown({ position: 0.5 }, at).element.querySelector<HTMLElement>('.apart');
    expect(mark(null)).toBeNull();
    expect(mark(0.2)?.style.getPropertyValue('--at')).toBe('0.2');
    expect(mark(0.2)?.classList).toContain('above');
    expect(mark(0.8)?.classList).not.toContain('above');
  });

  it('marks where to bring the turntable’s pitch, on a record', () => {
    expect(shown().element.querySelector('.notch')).toBeNull();
    const { element } = shown({ held: true, matching: 1.02, matchingAt: 0.6 });
    expect(element.querySelector<HTMLElement>('.notch')?.style.getPropertyValue('--at')).toBe(
      '0.6',
    );
  });
});

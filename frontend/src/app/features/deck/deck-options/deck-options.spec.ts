import { TestBed } from '@angular/core/testing';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { EngineService } from '../../../core/services/engine.service';
import { FxChainsService } from '../../../core/services/fx-chains.service';
import { DeckOptions } from './deck-options';
import type { ControlState } from '../../../core/models/engine';
import type { DeckSettings, EngineStatus, MixerState } from '../../../core/models/backend';

describe('the effects of a deck in its options', () => {
  beforeEach(() => mockIPC(() => undefined));
  afterEach(() => {
    clearMocks();
    vi.restoreAllMocks();
  });

  function shown(held: number | null = null) {
    const engine = TestBed.inject(EngineService);
    engine.controls.set({
      mixer: {
        fxChains: [
          { id: 1, name: 'Build' },
          { id: 4, name: 'Gate' },
        ],
      } as MixerState,
      routing: { internal: false },
      preferences: { choices: { tempoRanges: [0.08] } },
    } as unknown as ControlState);
    engine.decks.set([{ tempoRange: 0.08, fx: { saved: held } } as DeckSettings]);
    engine.status.set({ decks: [{ loaded: true }] } as EngineStatus);
    const chains = TestBed.inject(FxChainsService);
    const fixture = TestBed.createComponent(DeckOptions);
    fixture.componentRef.setInput('deck', 0);
    fixture.detectChanges();
    const element = fixture.nativeElement as HTMLElement;
    const key = () => element.querySelector<HTMLButtonElement>('.saved')!;
    const entries = () => [...element.querySelectorAll<HTMLButtonElement>('.chain')];
    return { chains, element, fixture, key, entries };
  }

  it('names the chain the deck holds on its key, the list closed', () => {
    const { key, element } = shown(4);
    expect(key().textContent?.trim()).toBe('Gate');
    expect(element.querySelector('.chains')).toBeNull();
  });

  it('says none when the deck holds none', () => {
    expect(shown().key().textContent?.trim()).toBe('None');
  });

  it('lists the chains with the held one marked, and puts one on the deck with a click', () => {
    const { chains, fixture, key, entries } = shown(4);
    const load = vi.spyOn(chains, 'load').mockResolvedValue(true);
    key().click();
    fixture.detectChanges();
    expect(entries().map((e) => e.textContent?.trim())).toEqual([
      'Build',
      'Gate',
      'Save the current effects…',
    ]);
    expect(entries().map((e) => e.classList.contains('is-held'))).toEqual([false, true, false]);
    entries()[0].click();
    expect(load).toHaveBeenCalledWith(0, 1);
  });

  it('forgets a chain with a right click only', () => {
    const { chains, fixture, key, entries } = shown();
    const forget = vi.spyOn(chains, 'forget').mockResolvedValue(true);
    key().click();
    fixture.detectChanges();
    entries()[1].click();
    expect(forget).not.toHaveBeenCalled();
    const event = new MouseEvent('contextmenu', { bubbles: true, cancelable: true });
    entries()[1].dispatchEvent(event);
    expect(forget).toHaveBeenCalledWith(4);
    expect(event.defaultPrevented).toBe(true);
  });

  it('keeps the effects under the name typed, Enter saving it and Escape giving up', async () => {
    const { chains, element, fixture, key, entries } = shown();
    const save = vi.spyOn(chains, 'save').mockResolvedValue(true);
    key().click();
    fixture.detectChanges();
    entries()[2].click();
    fixture.detectChanges();
    const input = element.querySelector<HTMLInputElement>('.chains input')!;
    expect(document.activeElement).toBe(input);
    input.value = '  Peak  ';
    input.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }));
    await fixture.whenStable();
    fixture.detectChanges();
    expect(save).toHaveBeenCalledWith(0, 'Peak');
    expect(element.querySelector('.chains input')).toBeNull();

    entries()[2].click();
    fixture.detectChanges();
    const escape = new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true });
    const again = element.querySelector<HTMLInputElement>('.chains input')!;
    again.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }));
    expect(save).toHaveBeenCalledTimes(1);
    again.dispatchEvent(escape);
    fixture.detectChanges();
    expect(element.querySelector('.chains input')).toBeNull();
  });
});

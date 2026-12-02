import { TestBed } from '@angular/core/testing';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { EngineService } from '../../../core/services/engine.service';
import { ControlState, FX_SLOTS } from '../../../core/models/engine';
import { FxUnit } from './fx-unit';
import type { EngineStatus, FxSettings, FxUnit as Unit } from '../../../core/models/backend';

describe('FxUnit', () => {
  let performed: [string, number][];

  beforeEach(() => mockIPC(() => undefined));

  afterEach(() => {
    clearMocks();
    vi.restoreAllMocks();
  });

  function unit(change: (unit: Unit) => void = () => undefined) {
    const slot: FxSettings = {
      kind: 'echo',
      enabled: false,
      mix: 0.5,
      amount: 0.5,
      param2: 0.5,
      beats: 1,
    };
    const unit: Unit = {
      slots: Array.from({ length: FX_SLOTS }, () => ({ ...slot })) as Unit['slots'],
      enabled: true,
      master: false,
      decks: [false, false, false, false],
      saved: null,
    };
    change(unit);
    const engine = TestBed.inject(EngineService);
    engine.status.set({ decks: [{}, {}] } as EngineStatus);
    engine.controls.set({ mixer: { unit, fxChains: [] } } as unknown as ControlState);
    performed = [];
    vi.spyOn(engine, 'perform').mockImplementation(async (id, value) => {
      performed.push([id, value]);
      return true;
    });
    const fixture = TestBed.createComponent(FxUnit);
    fixture.detectChanges();
    return { fixture, element: fixture.nativeElement as HTMLElement };
  }

  const keys = (element: HTMLElement, selector: string) =>
    [...element.querySelectorAll<HTMLButtonElement>(selector)].map((b) => b.textContent!.trim());

  it('plays on the master or on the decks in use, and says when on nothing', () => {
    const { element } = unit();
    expect(keys(element, '.places button')).toEqual(['MASTER', 'A', 'B']);
    expect(element.querySelector('.hint')).not.toBeNull();
    element.querySelectorAll<HTMLButtonElement>('.places button')[2].click();
    element.querySelectorAll<HTMLButtonElement>('.places button')[0].click();
    expect(performed).toEqual([
      ['unit.deck2.on', 1],
      ['unit.master.on', 1],
    ]);
  });

  it('puts an effect in the slot chosen, lit there and marked from the others', () => {
    const { fixture, element } = unit((u) => {
      u.decks[0] = true;
      u.slots[0] = { ...u.slots[0], kind: 'reverb', enabled: true };
    });
    expect(element.querySelector('.hint')).toBeNull();
    const pad = (label: string) =>
      [...element.querySelectorAll<HTMLButtonElement>('.pads button')].find(
        (b) => b.textContent!.trim() === label,
      )!;
    expect(pad('VERB').classList).toContain('is-hot');
    element.querySelectorAll<HTMLButtonElement>('.slots button')[2].click();
    fixture.detectChanges();
    expect(pad('VERB').classList).not.toContain('is-hot');
    expect(pad('VERB').style.getPropertyValue('--tag')).not.toBe('');
    pad('GATE').click();
    expect(performed).toEqual([['unit.fx3.gate', 1]]);
  });
});

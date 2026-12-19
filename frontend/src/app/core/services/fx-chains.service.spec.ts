import { TestBed } from '@angular/core/testing';
import { ControlState } from '../models/engine';
import { EngineService } from './engine.service';
import { FxChainsService } from './fx-chains.service';
import type { DeckSettings, MixerState } from '../models/backend';

const CHAINS = [
  { id: 1, name: 'Build' },
  { id: 4, name: 'Gate' },
];

function setUp(held: number | null) {
  const engine = TestBed.inject(EngineService);
  engine.controls.set({ mixer: { fxChains: CHAINS } as MixerState } as ControlState);
  engine.decks.set([{ fx: { saved: held } }, { fx: { saved: null } }] as DeckSettings[]);
  return { engine, chains: TestBed.inject(FxChainsService) };
}

describe('FxChainsService', () => {
  afterEach(() => vi.restoreAllMocks());

  it('lists the chains saved and tells the one a deck holds', () => {
    const { chains } = setUp(4);
    expect(chains.saved()).toEqual(CHAINS);
    expect(chains.held(0)).toEqual(CHAINS[1]);
    expect(chains.held(1)).toBeNull();
  });

  it('holds none once the chain a deck had was forgotten', () => {
    const { chains } = setUp(9);
    expect(chains.held(0)).toBeNull();
  });

  it('asks the backend to put a chain on a deck, to keep its effects and to forget a chain', () => {
    const { engine, chains } = setUp(null);
    const calls: [string, Record<string, unknown>][] = [];
    vi.spyOn(engine, 'call').mockImplementation(async (command, args) => {
      calls.push([command, args]);
      return true;
    });
    chains.load(1, 4);
    chains.save(0, 'Build');
    chains.forget(1);
    expect(calls).toEqual([
      ['load_fx_chain', { deck: 1, id: 4 }],
      ['save_fx_chain', { deck: 0, name: 'Build' }],
      ['delete_fx_chain', { id: 1 }],
    ]);
  });
});

import { TestBed } from '@angular/core/testing';
import { EngineService } from './engine.service';
import { DeckKeysService } from './deck-keys.service';
import type { DeckStatus, EngineStatus, LoopStatus } from '../models/backend';

describe('DeckKeysService', () => {
  const setUp = (looping: Partial<LoopStatus>) => {
    const engine = TestBed.inject(EngineService);
    engine.status.set({ decks: [{ looping }] as DeckStatus[] } as EngineStatus);
    const pressed: string[] = [];
    vi.spyOn(engine, 'press').mockImplementation(async (deck, action) => {
      pressed.push(`${deck} ${action}`);
      return true;
    });
    const turned: string[] = [];
    vi.spyOn(engine, 'turn').mockImplementation(async (target, on) => {
      turned.push(`${target} ${on}`);
      return true;
    });
    return { keys: TestBed.inject(DeckKeysService), pressed, turned };
  };

  it('mutes a stem and sets a loop of the deck’s size by their keys', () => {
    const { keys, pressed } = setUp({ active: false, loopInS: null });
    keys.toggleStem(0, 'drums');
    keys.autoLoop(0);
    expect(pressed).toEqual(['0 drums', '0 loop.size']);
  });

  it('sets a loop by hand with one key: its start, its end, then out of it', () => {
    const start = setUp({ active: false, loopInS: null });
    start.keys.manualLoop(0);
    expect(start.pressed).toEqual(['0 loop.in']);

    TestBed.resetTestingModule();
    const end = setUp({ active: false, loopInS: 12 });
    end.keys.manualLoop(0);
    expect(end.pressed).toEqual(['0 loop.out']);

    TestBed.resetTestingModule();
    const out = setUp({ active: true, loopInS: null });
    out.keys.manualLoop(0);
    expect(out.pressed).toEqual(['0 reloop']);
  });

  it('resizes the loop playing along with the deck’s size', async () => {
    const still = setUp({ active: false });
    await still.keys.resizeLoop(0, 0.5);
    expect(still.pressed).toEqual(['0 size.halve']);

    TestBed.resetTestingModule();
    const playing = setUp({ active: true });
    await playing.keys.resizeLoop(0, 2);
    expect(playing.pressed).toEqual(['0 size.double', '0 loop.double']);
  });

  it('turns slip of a deck and quantize of all', () => {
    const { keys, turned } = setUp({});
    keys.setSlip(1, true);
    keys.setQuantize(false);
    expect(turned).toEqual(['deck2.slip true', 'general.quantize false']);
  });
});

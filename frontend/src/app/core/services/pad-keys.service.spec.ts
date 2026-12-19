import { TestBed } from '@angular/core/testing';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { EngineService } from './engine.service';
import { PadKeysService } from './pad-keys.service';
import type { ControlState } from '../models/engine';
import type { Cue, PadPageNames, TrackInfo } from '../models/backend';

describe('PadKeysService', () => {
  afterEach(() => {
    clearMocks();
    vi.restoreAllMocks();
  });

  function setUp() {
    const engine = TestBed.inject(EngineService);
    const calls: string[] = [];
    vi.spyOn(engine, 'press').mockImplementation(async (deck, action, down = true) => {
      calls.push(`${deck} ${action} ${down}`);
      return true;
    });
    vi.spyOn(engine, 'perform').mockImplementation(async (target, value) => {
      calls.push(`${target} ${value}`);
      return true;
    });
    vi.spyOn(engine, 'call').mockImplementation(async (command, args) => {
      calls.push(`${command} ${JSON.stringify(args)}`);
      return true;
    });
    return { engine, calls, keys: TestBed.inject(PadKeysService) };
  }

  it('finds a hot cue of the track by its slot, and sets, jumps to or deletes it', () => {
    const { engine, calls, keys } = setUp();
    const cue = { slot: { hot: 2 }, positionS: 12 } as Cue;
    engine.tracks.set([{ cues: [{ slot: 'main' } as Cue, cue] } as TrackInfo, null]);
    expect(keys.hotCue(0, 2)).toBe(cue);
    expect(keys.hotCue(0, 1)).toBeNull();
    expect(keys.hotCue(1, 2)).toBeNull();
    keys.pressHotCue(0, 2);
    keys.deleteHotCue(0, 2);
    expect(calls).toEqual(['0 hotcue3 true', '0 hotcue3.delete true']);
  });

  it('presses a pad by the action the backend names it, and lets it go', () => {
    const { calls, keys } = setUp();
    keys.pad(1, 'roll.1', true);
    keys.pad(1, 'roll.1', false);
    expect(calls).toEqual(['1 roll.1 true', '1 roll.1 false']);
  });

  it('puts an effect in the slot the pads act on while held, the first as `fx`, the next as `fx2`', () => {
    const { engine, calls, keys } = setUp();
    expect(keys.shownSlot(0)).toBe(0);
    engine.controls.set({ perform: [{ fxShown: 0 }, { fxShown: 2 }] } as unknown as ControlState);
    expect([keys.shownSlot(0), keys.shownSlot(1)]).toEqual([0, 2]);
    keys.pressEffect(0, 0, 'echo', true);
    keys.pressEffect(1, 2, 'pingPong', true);
    keys.pressEffect(1, 2, 'pingPong', false);
    expect(calls).toEqual(['deck1.fx.echo 1', 'deck2.fx3.pingPong 1', 'deck2.fx3.pingPong 0']);
  });

  it('plays, ejects and takes off the sound of a sampler slot', () => {
    const { calls, keys } = setUp();
    keys.triggerSample(0, 3);
    keys.clearSample(1, 0);
    keys.takeSampleOff(0, 5);
    expect(calls).toEqual([
      'deck1.sample4 1',
      'deck2.sample1.eject 1',
      'take_sample_off {"deck":0,"slot":5}',
    ]);
  });

  it('asks the backend for the pads once, and again next time if it failed', async () => {
    const pages = [{ page: 'loops', pads: [] }] as PadPageNames[];
    let asked = 0;
    let answer: () => PadPageNames[] = () => {
      throw 'no pads';
    };
    mockIPC(() => {
      asked++;
      return answer();
    });
    const { engine, keys } = setUp();
    await keys.loadPages();
    expect(engine.error()).toBe('no pads');
    expect(keys.pages()).toEqual([]);
    answer = () => pages;
    await keys.loadPages();
    await keys.loadPages();
    expect(keys.pages()).toEqual(pages);
    expect(asked).toBe(2);
  });
});

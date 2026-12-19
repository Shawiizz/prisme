import { TestBed } from '@angular/core/testing';
import { ControlState } from '../models/engine';
import { EngineService } from './engine.service';
import { MixerService } from './mixer.service';
import type { MixerState, RoutingState } from '../models/backend';

describe('MixerService', () => {
  it('shows the mixer the backend tells, the same as it tells other sections', () => {
    const engine = TestBed.inject(EngineService);
    const mixer = TestBed.inject(MixerService);
    const told = {
      mixer: { limiter: false } as MixerState,
      routing: { mic: { on: true } } as RoutingState,
    } as ControlState;
    engine.controls.set(told);
    const mic = mixer.mic();
    expect([mixer.limiter(), mic.on]).toEqual([false, true]);
    engine.controls.set({ ...told, loading: [true, false, false, false] });
    expect(mixer.mic()).toBe(mic);
  });
});

describe('the channels', () => {
  afterEach(() => vi.restoreAllMocks());

  it('have the backend perform what their knobs, faders and keys drive, as a controller would', () => {
    const engine = TestBed.inject(EngineService);
    const performed: [string, number][] = [];
    const record = async (target: string, value: number) => {
      performed.push([target, value]);
      return true;
    };
    vi.spyOn(engine, 'perform').mockImplementation(record);
    vi.spyOn(engine, 'move').mockImplementation(record);
    const mixer = TestBed.inject(MixerService);
    mixer.setTrim(0, 0.4);
    mixer.setEq(1, 'low', 0.25);
    mixer.toggleKill(1, 'high');
    mixer.setVolume(0, 0.9);
    mixer.setDeckCue(0, false);
    mixer.soloCue(1);
    mixer.setCrossfader(0.5);
    mixer.setCueMix(0.3);
    mixer.setHeadphoneLevel(0.8);
    mixer.setStemLevel(1, 'drums', 0.6);
    mixer.toggleStem(0, 'vocals');
    expect(performed).toEqual([
      ['deck1.trim', 0.4],
      ['deck2.eq.low', 0.25],
      ['deck2.eq.high.kill.toggle', 1],
      ['deck1.volume', 0.9],
      ['deck1.headphones.off', 1],
      ['deck2.headphones.solo', 1],
      ['mixer.crossfader', 0.5],
      ['mixer.cueMix', 0.3],
      ['mixer.headphones', 0.8],
      ['deck2.drums.level', 0.6],
      ['deck1.vocals', 1],
    ]);
  });
});

import { TestBed } from '@angular/core/testing';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { EngineService } from './engine.service';
import { StemActivityService } from './stem-activity.service';
import type { Separation, TrackInfo } from '../models/backend';

const track = (loadId: number, separation: Separation) =>
  ({ loadId, separation, partial: false }) as unknown as TrackInfo;

describe('StemActivityService', () => {
  let asked: number;
  beforeEach(() => {
    asked = 0;
    mockIPC((command) => {
      if (command !== 'stem_activity') return undefined;
      asked++;
      // two parts of three slices each
      return new Uint8Array([2, 1, 2, 3, 4, 5, 6]).buffer;
    });
  });
  afterEach(() => clearMocks());

  it('keep the activity of a deck until its stems change', async () => {
    const activity = TestBed.inject(StemActivityService);
    const engine = TestBed.inject(EngineService);
    engine.tracks.set([track(1, 'vocals'), null]);
    TestBed.tick();
    await new Promise((resolve) => setTimeout(resolve));
    expect(activity.of(0)?.map((part) => [...part])).toEqual([
      [1, 2, 3],
      [4, 5, 6],
    ]);
    expect(activity.of(1)).toBeNull();

    engine.tracks.set([track(1, 'vocals'), null]);
    TestBed.tick();
    expect(asked).toBe(1);

    engine.tracks.set([track(1, 'full'), null]);
    TestBed.tick();
    expect(activity.of(0)).toBeNull();
    expect(asked).toBe(2);
  });
});

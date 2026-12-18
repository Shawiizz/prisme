import { TestBed } from '@angular/core/testing';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { ControlState } from '../models/engine';
import { EngineService } from './engine.service';
import { PreviewService, shareOf } from './preview.service';
import type { EngineStatus, PreviewTrack } from '../models/backend';

describe('shareOf', () => {
  it('is where a position is in a duration, kept within the track', () => {
    expect(shareOf(50, 200)).toBe(0.25);
    expect(shareOf(-3, 200)).toBe(0);
    expect(shareOf(250, 200)).toBe(1);
    expect(shareOf(10, 0)).toBe(0);
  });
});

describe('PreviewService', () => {
  let engine: EngineService;
  let preview: PreviewService;
  let calls: [string, Record<string, unknown>][];

  beforeEach(() => {
    mockIPC(() => undefined);
    engine = TestBed.inject(EngineService);
    preview = TestBed.inject(PreviewService);
    calls = [];
    vi.spyOn(engine, 'call').mockImplementation(async (command, args = {}) => {
      calls.push([command, args]);
      return true;
    });
    vi.spyOn(engine, 'perform').mockImplementation(async (target, value) => {
      calls.push([target, { value }]);
      return true;
    });
  });

  afterEach(() => {
    vi.restoreAllMocks();
    clearMocks();
  });

  function previewing(positionS: number, id = 7) {
    const track = { id, title: 'A', key: 1, keys: 4, waveformReady: false } as PreviewTrack;
    engine.controls.set({ preview: { track, opening: null } } as ControlState);
    engine.status.set({
      preview: { id, positionS, durationS: 200, waiting: false },
    } as EngineStatus);
  }

  it('asks the backend for the key point of a track, the same call for each press', () => {
    preview.play('C:/a.mp3');
    preview.play('C:/a.mp3');
    preview.play('C:/b.mp3');
    expect(calls).toEqual([
      ['play_preview', { path: 'C:/a.mp3' }],
      ['play_preview', { path: 'C:/a.mp3' }],
      ['play_preview', { path: 'C:/b.mp3' }],
    ]);
  });

  it('stops through the action and seeks as a share of the track', () => {
    preview.stop();
    preview.seek(0.4);
    expect(calls).toEqual([
      ['library.preview.stop', { value: 1 }],
      ['seek_preview', { share: 0.4 }],
    ]);
  });

  it('tells how far the track previewed is played, once the engine reports it', () => {
    engine.controls.set({
      preview: { track: { id: 7 } as PreviewTrack, opening: null },
    } as ControlState);
    expect(preview.progress()).toBeNull();
    previewing(50);
    expect(preview.progress()).toBe(0.25);
    previewing(120);
    expect(preview.progress()).toBe(0.6);
  });

  it('ignores the status of a track other than the one told', () => {
    previewing(50);
    engine.status.set({
      preview: { id: 8, positionS: 100, durationS: 200, waiting: false },
    } as EngineStatus);
    expect(preview.status()).toBeNull();
    expect(preview.progress()).toBeNull();
  });
});

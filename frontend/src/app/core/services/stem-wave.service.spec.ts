import { TestBed } from '@angular/core/testing';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { EngineService } from './engine.service';
import { StemWaveService } from './stem-wave.service';
import type { TrackInfo } from '../models/backend';

describe('StemWaveService', () => {
  afterEach(() => clearMocks());

  it('asks for the waveform of each part of a separated track, nothing for a track alone', async () => {
    const asked: string[] = [];
    mockIPC((command) => {
      asked.push(command);
      return new Uint8Array([2, 1, 2, 3, 4]).buffer;
    });
    const waves = TestBed.inject(StemWaveService);
    const engine = TestBed.inject(EngineService);
    engine.tracks.set([{ loadId: 1, separation: 'vocals', partial: false } as TrackInfo, null]);
    TestBed.tick();
    await new Promise((resolve) => setTimeout(resolve));
    expect(asked).toEqual(['stem_waveform']);
    expect(waves.of(0)?.map((row) => [...row])).toEqual([
      [1, 2],
      [3, 4],
    ]);
    expect(waves.of(1)).toBeNull();
  });
});

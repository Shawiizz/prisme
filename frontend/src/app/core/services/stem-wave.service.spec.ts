import { TestBed } from '@angular/core/testing';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { EngineService } from './engine.service';
import { StemWaveService } from './stem-wave.service';
import type { TrackInfo } from '../models/backend';

describe('StemWaveService', () => {
  afterEach(() => clearMocks());

  it('asks for the waveform of each part of a separated track, nothing for a track alone', async () => {
    const asked: string[] = [];
    mockIPC((command, args) => {
      asked.push(`${command} ${(args as { fine: boolean }).fine}`);
      if (command === 'stem_cover') {
        const bytes = new ArrayBuffer(13);
        const view = new DataView(bytes);
        view.setUint8(0, 2);
        view.setUint32(1, 2, true);
        view.setUint32(9, 2, true);
        return bytes;
      }
      return new Uint8Array([1, 2, 3, 4]).buffer;
    });
    const waves = TestBed.inject(StemWaveService);
    const engine = TestBed.inject(EngineService);
    engine.tracks.set([{ loadId: 1, separation: 'vocals', partial: false } as TrackInfo, null]);
    TestBed.tick();
    await new Promise((resolve) => setTimeout(resolve));
    expect(asked).toEqual(['stem_cover true', 'stem_rows true']);
    expect(waves.of(0)?.parts.map((row) => [...row])).toEqual([
      [1, 2],
      [3, 4],
    ]);
    expect(waves.of(0)?.covered).toBeNull();
    expect(waves.of(1)).toBeNull();
  });
});

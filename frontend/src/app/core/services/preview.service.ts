import { Injectable, computed, effect, inject, signal, untracked } from '@angular/core';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { Waveform, decodeWaveform } from '../models/engine';
import { EngineService } from './engine.service';
import { MixerService } from './mixer.service';

/**
 * The preview: a track of the library heard in the headphones alone before it goes on a deck,
 * from one of its key points. The backend previews the selected track (`library.preview`) or
 * one the screen names (a press again on it goes to its next key point), and tells what it previews with the engine's state; the engine stops it at the
 * end of the track, when the track is loaded on a deck, or when the audio restarts, and the
 * backend then tells it previews nothing. Its
 * waveform comes from the library, or once its file is read (`preview-update`).
 */
@Injectable({ providedIn: 'root' })
export class PreviewService {
  private readonly engine = inject(EngineService);
  private readonly mixer = inject(MixerService);

  /** The track previewed, from when the engine has it. */
  readonly track = computed(() => this.engine.told().preview.track);
  private readonly trackId = computed(() => this.track()?.id ?? null);
  readonly waveform = signal<Waveform | null>(null);
  /** Where the preview plays, once the engine reports it. */
  readonly status = computed(() => {
    const status = this.engine.status()?.preview ?? null;
    return status !== null && status.id === this.trackId() ? status : null;
  });
  /** How far the preview is in its track, 0 to 1, once the engine reports it. */
  readonly progress = computed(() => {
    const status = this.status();
    return status ? shareOf(status.positionS, status.durationS) : null;
  });
  /** The headphones are apart from what the audience hears: a preview can be heard. */
  readonly heard = computed(
    () => this.engine.audioRunning() && this.mixer.headphonesInUse() !== null,
  );

  constructor() {
    // from the backend's first status on: the service starts with the app
    effect(() => {
      const id = this.engine.ready() ? this.trackId() : null;
      untracked(() => {
        this.waveform.set(null);
        if (id !== null && this.track()?.waveformReady) void this.fetchWaveform(id);
      });
    });
  }

  /** The track at `path` is previewed, or about to be. */
  previews(path: string): boolean {
    const { track, opening } = this.engine.told().preview;
    return track?.path === path || opening === path;
  }

  async init(): Promise<void> {
    await listen<number>('preview-update', ({ payload: id }) => {
      if (id === this.trackId()) void this.fetchWaveform(id);
    });
  }

  /** Previews `path` from its first key point in place of the track previewed, or from its
   * next one if it is the one previewed. */
  play(path: string) {
    return this.engine.call('play_preview', { path });
  }

  stop() {
    return this.engine.perform('library.preview.stop', 1);
  }

  /** The preview put at `share` (0 to 1) of its track. */
  seek(share: number) {
    return this.engine.call('seek_preview', { share });
  }

  private async fetchWaveform(id: number) {
    const waveform = decodeWaveform(await invoke<ArrayBuffer>('preview_waveform', { id }));
    if (waveform && this.trackId() === id) this.waveform.set(waveform);
  }
}

/** `positionS` as a share of `durationS`, kept within the track. */
export function shareOf(positionS: number, durationS: number): number {
  return durationS > 0 ? Math.min(Math.max(positionS / durationS, 0), 1) : 0;
}

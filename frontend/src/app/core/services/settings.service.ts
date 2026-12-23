import { Injectable, computed, inject, signal } from '@angular/core';
import { invoke } from '@tauri-apps/api/core';
import { save } from '@tauri-apps/plugin-dialog';
import { decimal } from '../../shared/time';
import { EngineService } from './engine.service';
import { cardAskedText } from '../errors';
import type { DeviceKey, Latency, TimecodeMaker } from '../models/backend';

/** The audio running, the timecode records Prisme reads, and diagnostics. What the audio runs on
 * is the connections' (see `RigService`). */
@Injectable({ providedIn: 'root' })
export class SettingsService {
  /** The timecode records Prisme reads, by maker. */
  readonly makers = signal<TimecodeMaker[]>([]);
  private readonly engine = inject(EngineService);
  /** The audio running. */
  readonly info = computed(() => this.engine.told().audio.info);
  /** The USB card the DJ is asked to let Prisme open, or refused it, in words. */
  readonly asked = computed(() => {
    const asked = this.engine.told().audio.asked;
    return asked ? cardAskedText(asked) : null;
  });
  /** The length of an audio period, `5.3 ms`, once the driver has called the engine. */
  readonly period = computed(() => {
    const ms = this.engine.status()?.health?.periodMs;
    return ms ? `${decimal(ms, 1)} ms` : null;
  });

  /** Loads the timecode records offered. */
  async init(): Promise<void> {
    this.makers.set(await invoke<TimecodeMaker[]>('timecode_formats'));
  }

  /** Asks where to save a diagnostic report and writes it; `false` if cancelled. */
  async saveDiagnostics(): Promise<boolean> {
    const path = await save({
      defaultPath: 'prisme-diagnostic.txt',
      filters: [{ name: 'Text', extensions: ['txt'] }],
    });
    if (!path) return false;
    await invoke('save_diagnostics', { path });
    return true;
  }

  /** Clicks played on `output` of `device` and their return timed on its `input` (from 1): the
   * round trip (ms). */
  async measureLatency(device: DeviceKey, output: number, input: number): Promise<number> {
    const measured = await invoke<Latency>('measure_latency', { device, output, input });
    return measured.roundTripMs;
  }
}

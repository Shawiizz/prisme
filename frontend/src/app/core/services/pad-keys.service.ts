import { Injectable, inject, signal } from '@angular/core';
import { invoke } from '@tauri-apps/api/core';
import { open } from '@tauri-apps/plugin-dialog';
import { hotOf } from '../cues';
import { errorText } from '../errors';
import { t } from '../i18n/i18n';
import { EngineService } from './engine.service';
import type { ActionId, Cue, DeckActionId, PadPageNames } from '../models/backend';

const sampleId = (deck: number, slot: number, action: '' | '.eject' = ''): ActionId =>
  `deck${deck + 1}.sample${slot + 1}${action}`;

/** What a deck's pads do when they are hit: hot cues, the pads of a mode (loops, rolls, beat
 * jumps, the slicer, fader cuts, effects) and the sampler's sounds. The backend performs them. */
@Injectable({ providedIn: 'root' })
export class PadKeysService {
  private readonly engine = inject(EngineService);
  /** The pads of each mode named by their action, as the backend sets them out (`loadPages`). */
  readonly pages = signal<PadPageNames[]>([]);
  private loading: Promise<void> | null = null;

  /** Asks the backend for the pads once: again next time, if it failed. */
  loadPages() {
    this.loading ??= invoke<PadPageNames[]>('pad_pages').then(
      (pages) => this.pages.set(pages),
      (e) => {
        this.loading = null;
        this.engine.error.set(errorText(e));
      },
    );
    return this.loading;
  }

  hotCue(deck: number, slot: number): Cue | null {
    return this.engine.tracks()[deck]?.cues.find((c) => hotOf(c) === slot) ?? null;
  }

  /** Jumps to the hot cue, or sets it there if the slot is empty. */
  pressHotCue(deck: number, slot: number) {
    return this.engine.press(deck, `hotcue${slot + 1}`);
  }

  deleteHotCue(deck: number, slot: number) {
    return this.engine.press(deck, `hotcue${slot + 1}.delete`);
  }

  /** The action of a pad of `deck` pressed (`held`) or let go, as the backend names it. */
  pad(deck: number, action: string, held: boolean) {
    return this.engine.press(deck, action as DeckActionId, held);
  }

  /** Asks for a sound and puts it in `slot`. */
  async chooseSample(deck: number, slot: number) {
    const extensions = await invoke<string[]>('audio_extensions');
    const path = await open({
      title: t('Sampler sound'),
      filters: [{ name: t('Audio'), extensions }],
    });
    if (path) await this.engine.call('load_sample', { deck, slot, path });
  }

  clearSample(deck: number, slot: number) {
    return this.engine.perform(sampleId(deck, slot, '.eject'), 1);
  }

  /** Plays `slot` at the sampler's level. */
  triggerSample(deck: number, slot: number) {
    return this.engine.perform(sampleId(deck, slot), 1);
  }

  /** The sound of `slot` stopped if it plays, else taken off its pad. */
  takeSampleOff(deck: number, slot: number) {
    return this.engine.call('take_sample_off', { deck, slot });
  }
}

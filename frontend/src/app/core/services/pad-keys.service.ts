import { Injectable, computed, inject, signal } from '@angular/core';
import { invoke } from '@tauri-apps/api/core';
import { open } from '@tauri-apps/plugin-dialog';
import { hotOf } from '../cues';
import { errorText } from '../errors';
import { t } from '../i18n/i18n';
import { sameItems } from '../same';
import { EngineService } from './engine.service';
import type { ActionId, Cue, DeckActionId, EffectKind, PadPageNames } from '../models/backend';

/** The id of the action of the slot `slot` of a deck's chain that puts `effect` in it. */
const effectId = (deck: number, slot: number, effect: EffectKind): ActionId => {
  const at = slot === 0 ? (`fx.${effect}` as const) : (`fx${slot + 1}.${effect}` as const);
  return `deck${deck + 1}.${at}`;
};

const sampleId = (deck: number, slot: number, action: '' | '.eject' = ''): ActionId =>
  `deck${deck + 1}.sample${slot + 1}${action}`;

/** What a deck's pads do when they are hit: hot cues, the pads of a mode (loops, rolls, beat
 * jumps, the slicer, fader cuts), effects and the sampler's sounds. The backend performs them. */
@Injectable({ providedIn: 'root' })
export class PadKeysService {
  private readonly engine = inject(EngineService);
  /** The pads of each mode named by their action, as the backend sets them out (`loadPages`). */
  readonly pages = signal<PadPageNames[]>([]);
  private loading: Promise<void> | null = null;
  /** The slot of each deck's effect chain its effects' pads act on, as the backend keeps it. */
  private readonly shownSlots = computed<number[]>(
    () => this.engine.controls()?.perform.map((d) => d.fxShown) ?? [],
    { equal: sameItems },
  );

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

  /** The slot of the chain of `deck` the effects' pads act on. */
  shownSlot(deck: number): number {
    return this.shownSlots()[deck] ?? 0;
  }

  /** Puts `effect` in the slot and switches it on while its pad is held (`held`), off once it
   * is let go. */
  pressEffect(deck: number, slot: number, effect: EffectKind, held: boolean) {
    return this.engine.perform(effectId(deck, slot, effect), held ? 1 : 0);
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

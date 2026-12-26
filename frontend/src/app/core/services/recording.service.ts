import { Injectable, computed, inject } from '@angular/core';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { t } from '../i18n/i18n';
import { EngineService } from './engine.service';
import { MixerService } from './mixer.service';
import { attempt } from '../errors';
import { PHONE } from '../platform';
import { NoticeService } from '../../shared/notice/notice';
import { deckLetter } from '../../shared/time';
import { recordingNotice } from '../recording-notice';
import type { Recording, RecordSource } from '../models/backend';

/** A source to record, as offered to the DJ. */
export interface RecordOption {
  source: RecordSource;
  label: string;
  /** The card the inputs are on, where there are several. */
  device: string | null;
  title: string;
}

/**
 * Recording the mix to a FLAC or WAV file in Documents/Prisme Recordings, with its tracklist
 * (text and CUE) from the history of the set. It takes what is cabled to the recording; with
 * nothing cabled there, the Rec menu offers what can be recorded, and what is started without asking
 * (`general.record`) takes the master.
 */
@Injectable({ providedIn: 'root' })
export class RecordingService {
  private readonly engine = inject(EngineService);
  private readonly mixer = inject(MixerService);
  private readonly notices = inject(NoticeService);

  readonly status = computed(() => this.engine.status()?.recording ?? null);
  /** The last recording finished. */
  readonly last = computed(() => this.engine.told().mixer.lastRecording);

  /** The software mixer's master, and each pair of inputs (a hardware mixer's record out), those
   * a deck reads its record on told apart. */
  readonly options = computed<RecordOption[]>(() =>
    this.mixer.recordOptions().map(({ source, inputs }) => {
      if (!inputs) {
        const title = t('What the software mixer plays');
        return { source, label: t('Master'), device: null, title };
      }
      const { device, first } = inputs;
      const pair = { from: first + 1, to: first + 2 };
      if (inputs.deck === null) {
        const title = t(
          "What comes into these inputs: plug the hardware mixer's record output there",
        );
        return { source, label: t('Inputs {from}-{to}', pair), device, title };
      }
      const deck = deckLetter(inputs.deck);
      return {
        source,
        label: t('Inputs {from}-{to}: deck {deck}', { ...pair, deck }),
        device,
        title: t('The record of deck {deck} comes in there: its timecode would be recorded', {
          deck,
        }),
      };
    }),
  );

  /** Records what is cabled to the recording; false with nothing cabled there: the DJ is to
   * choose. */
  startCabled(): boolean {
    if (!this.mixer.recordCabled()) return false;
    this.start({ kind: 'cabled' });
    return true;
  }

  start(source: RecordSource) {
    return this.engine.call('start_recording', { source });
  }

  /** Tells where each recording went as it ends, whatever ended it (the Rec key, a
   * controller, the audio lost). */
  async init(): Promise<void> {
    await listen<Recording>('recording-saved', (e) => this.saved(e.payload));
  }

  stop() {
    return this.engine.call('stop_recording', {});
  }

  private saved(recording: Recording) {
    this.notices.show({
      ...recordingNotice(recording, PHONE),
      // a phone shows no folders: the notice says where it went
      actions: PHONE
        ? []
        : [
            {
              label: t('Show in folder'),
              run: () =>
                attempt(this.engine.error, () =>
                  invoke('show_recording', { path: recording.path }),
                ),
            },
          ],
    });
  }
}

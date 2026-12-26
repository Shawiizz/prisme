import { Component, computed, inject } from '@angular/core';
import { t } from '../../core/i18n/i18n';
import { TPipe } from '../../core/i18n/t.pipe';
import { MixerService } from '../../core/services/mixer.service';
import { PreferencesService } from '../../core/services/preferences.service';
import { Choice, ConnectionChoice, ConnectionSwitch } from './connection-set';
import { PatchBoard } from './patch-board';
import type { CrossfaderCurve, EqCut, RecordFormat } from '../../core/models/backend';

/** How the mixer sounds: how far its EQ cuts, the crossfader's curve, the limiter, how far the
 * music ducks under the microphone, and what a recording is written in. */
@Component({
  selector: 'app-mixer-drawer',
  imports: [ConnectionChoice, ConnectionSwitch, TPipe],
  template: `
    @if (mixer.channels()) {
      <app-connection-choice
        [name]="'EQ knobs, full left' | t"
        [choices]="cuts()"
        [value]="mixer.eqCut()"
        (chosen)="mixer.setEqCut($event)"
      />
    }
    @if (software()) {
      <app-connection-choice
        [name]="'Crossfader curve' | t"
        [choices]="curves()"
        [value]="mixer.crossfaderCurve()"
        (chosen)="mixer.setCrossfaderCurve($event)"
      />
      <app-connection-switch
        [name]="'Master limiter' | t"
        [checked]="mixer.limiter()"
        (toggled)="mixer.setLimiter($event)"
      />
      <app-connection-choice
        [name]="'Talkover' | t"
        [choices]="depths()"
        [value]="mixer.talkoverDepthDb()"
        (chosen)="mixer.setTalkoverDepth($event)"
      />
    }
    <app-connection-choice
      [name]="'Recording format' | t"
      [choices]="formats"
      [value]="preferences.dj().recordFormat"
      (chosen)="preferences.set('recordFormat', $event)"
    />
  `,
  styles: ':host { display: block; }',
})
export class MixerDrawer {
  protected readonly mixer = inject(MixerService);
  protected readonly preferences = inject(PreferencesService);
  private readonly board = inject(PatchBoard);

  /** Prisme mixes: with a mixer of the DJ's, its settings do nothing but the EQ's, once driven. */
  protected readonly software = computed(() => !this.board.mixedOutside());
  protected readonly cuts = computed<Choice<EqCut>[]>(() => [
    { id: 'whole', label: t('Silence') },
    { id: 'part', label: '−26 dB' },
  ]);
  protected readonly curves = computed<Choice<CrossfaderCurve>[]>(() => [
    { id: 'smooth', label: t('Smooth') },
    { id: 'sharp', label: t('Sharp') },
  ]);
  protected readonly depths = computed<Choice<number>[]>(() =>
    this.preferences.choices().talkoverDepths.map((db) => ({ id: db, label: `−${-db} dB` })),
  );
  protected readonly formats: Choice<RecordFormat>[] = [
    { id: 'flac', label: 'FLAC' },
    { id: 'wav', label: 'WAV' },
  ];
}

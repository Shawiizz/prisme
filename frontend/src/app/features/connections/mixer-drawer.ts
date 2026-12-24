import { Component, computed, inject } from '@angular/core';
import { t } from '../../core/i18n/i18n';
import { TPipe } from '../../core/i18n/t.pipe';
import { MixerService } from '../../core/services/mixer.service';
import { PreferencesService } from '../../core/services/preferences.service';
import { RigService } from '../../core/services/rig.service';
import { Choice, ConnectionChoice, ConnectionSwitch } from './connection-set';
import { ConnectionsBoard } from './connections-board';
import type { CrossfaderCurve, Mixing, RecordFormat } from '../../core/models/backend';

/** The mixer: whose it is, and how it sounds: the crossfader's curve, the limiter, how far the
 * music ducks under the microphone, and what a recording is written in. */
@Component({
  selector: 'app-mixer-drawer',
  imports: [ConnectionChoice, ConnectionSwitch, TPipe],
  template: `
    @if (mixings(); as mixings) {
      <app-connection-choice
        [name]="'Mixing' | t"
        [choices]="mixings"
        [value]="mixing()"
        (chosen)="mix($event)"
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
  private readonly rig = inject(RigService);
  private readonly board = inject(ConnectionsBoard);

  protected readonly mixing = computed(() => this.rig.schematic().mixing);
  /** Prisme mixes some of the decks: with a mixer of the DJ's for all, its settings do nothing. */
  protected readonly software = computed(() => this.mixing() !== 'external');
  protected readonly mixings = computed<Choice<Mixing>[] | null>(() => {
    const mixers = this.board.mixers();
    return (
      mixers && [
        { id: 'software', label: mixers.software },
        { id: 'external', label: mixers.external },
      ]
    );
  });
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

  protected mix(mixing: Mixing) {
    if (mixing !== 'both') void this.rig.setMixing(mixing);
  }
}

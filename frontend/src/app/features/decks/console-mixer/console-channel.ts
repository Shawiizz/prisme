import { Component, booleanAttribute, computed, inject, input, output } from '@angular/core';
import { Text, t } from '../../../core/i18n/i18n';
import { TPipe } from '../../../core/i18n/t.pipe';
import { deckStems } from '../../../core/deck-stems';
import { BANDS } from '../../../core/models/engine';
import { EngineService } from '../../../core/services/engine.service';
import { MixerService } from '../../../core/services/mixer.service';
import { AssignTarget, deckAction } from '../../../shared/assign/assign';
import { Fader } from '../../../shared/fader/fader';
import { Knob } from '../../../shared/knob/knob';
import { meterSegments } from '../../../shared/meter';
import { ViewService } from '../../../core/services/view.service';
import { percent } from '../../../shared/readout';
import { deckLetter } from '../../../shared/time';
import type { Band, KnobState } from '../../../core/models/backend';

/** The EQ bands from the top down, each named on the channel and with what clicking its name does. */
const EQ: { band: Band; label: string; killTitle: Text }[] = [
  { band: 'high', label: 'HIGH', killTitle: () => t('Click to kill the highs') },
  { band: 'mid', label: 'MID', killTitle: () => t('Click to kill the mids') },
  { band: 'low', label: 'LOW', killTitle: () => t('Click to kill the bass') },
];

/** Segments of the channel's level. */
const LEVEL_SEGMENTS = 28;

/** How each stem is named on its knob. */
const STEM_LABELS = {
  vocals: 'VOCAL',
  drums: 'DRUMS',
  bass: 'BASS',
  melody: 'MELO',
  instrumental: 'INST',
};

/**
 * A deck's channel of the software mixer: its trim and EQ (or, with STEM, the levels of its
 * stems when its track is separated), its filter, the headphones key, the volume fader and its
 * level.
 * `mirrored`, the level is on the left and the knobs on the right: the two channels of a
 * mixer are one the image of the other, their levels in the middle.
 */
@Component({
  selector: 'app-console-channel',
  host: { '[class.mirrored]': 'mirrored()' },
  templateUrl: './console-channel.html',
  styleUrl: './console-channel.scss',
  imports: [Knob, Fader, TPipe, AssignTarget],
})
export class ConsoleChannel {
  readonly deck = input.required<number>();
  /** The knobs are the stems' levels, as far as the track is separated. */
  readonly stem = input(false);
  readonly stemChange = output<boolean>();
  readonly mirrored = input(false, { transform: booleanAttribute });

  protected readonly engine = inject(EngineService);
  protected readonly mixer = inject(MixerService);
  protected readonly view = inject(ViewService);
  private readonly stems = deckStems(this.deck);
  protected readonly eq = EQ;
  protected readonly stemLabels = STEM_LABELS;
  protected readonly percent = percent;
  protected readonly knobs = computed(() => this.mixer.stripKnobs(this.deck()));
  protected readonly stemKnobs = this.stems.knobs;
  protected readonly stemmable = computed(() => this.stemKnobs().length > 0);
  protected readonly stemmed = computed(() => this.stem() && this.stemmable());
  protected readonly volume = computed(() => this.engine.decks()[this.deck()].volume);
  protected readonly cued = computed(() => this.engine.decks()[this.deck()].cue);
  protected readonly letter = computed(() => deckLetter(this.deck()));
  protected readonly level = meterSegments(
    () => this.engine.status()?.meters.decks[this.deck()],
    LEVEL_SEGMENTS,
  );

  /** The action `name` of this deck, for the assigning mode. */
  protected action(name: string): string {
    return deckAction(this.deck(), name);
  }

  protected eqState(band: Band): KnobState {
    return this.knobs().eq[BANDS.indexOf(band)];
  }

  protected killed(band: Band): boolean {
    return this.mixer.strip(this.deck()).kills[BANDS.indexOf(band)];
  }
}

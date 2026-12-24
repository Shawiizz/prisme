import { Component, computed, inject, input, signal } from '@angular/core';
import { TPipe } from '../../../core/i18n/t.pipe';
import { EngineService } from '../../../core/services/engine.service';
import { LayerService, PER_LAYER } from '../../../core/services/layer.service';
import { MixerService } from '../../../core/services/mixer.service';
import { AssignTarget } from '../../../shared/assign/assign';
import { Fader } from '../../../shared/fader/fader';
import { Knob } from '../../../shared/knob/knob';
import { deckLetter } from '../../../shared/time';
import { MiniMixer } from '../mini-mixer/mini-mixer';
import { BeatFx } from './beat-fx';
import { ConsoleChannel } from './console-channel';

/**
 * The mixer between the two decks of the console, as a mixer is laid out: the channels of the
 * software mixer, their levels between them, then the crossfader with the layers to choose from
 * when there are more than one, the effects of the mixer once a controller puts them on a deck,
 * and the headphones' mix and level. With an external mixer there is nothing to play here: it
 * tells the level sent to each deck.
 */
@Component({
  selector: 'app-console-mixer',
  templateUrl: './console-mixer.html',
  styleUrl: './console-mixer.scss',
  imports: [BeatFx, ConsoleChannel, Fader, Knob, MiniMixer, TPipe, AssignTarget],
})
export class ConsoleMixer {
  /** The two decks of the layer shown, left to right. */
  readonly decks = input.required<number[]>();

  private readonly engine = inject(EngineService);
  protected readonly layers = inject(LayerService);
  protected readonly mixer = inject(MixerService);
  /** The decks whose channel shows the levels of their stems, whatever the layer. */
  protected readonly stemmed = signal<ReadonlySet<number>>(new Set());
  /** What each layer's key tells: the letters of its decks. */
  protected readonly tiles = computed(() =>
    Array.from({ length: this.layers.count() }, (_, layer) =>
      this.engine
        .deckIndexes()
        .slice(layer * PER_LAYER, (layer + 1) * PER_LAYER)
        .map(deckLetter)
        .join(' '),
    ),
  );

  protected setStemmed(deck: number, on: boolean) {
    this.stemmed.update((set) => {
      const next = new Set(set);
      if (on) next.add(deck);
      else next.delete(deck);
      return next;
    });
  }
}

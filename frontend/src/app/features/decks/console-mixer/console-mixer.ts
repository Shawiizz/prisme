import { Component, computed, inject, input, signal } from '@angular/core';
import { TPipe } from '../../../core/i18n/t.pipe';
import { LayerService } from '../../../core/services/layer.service';
import { MixerService } from '../../../core/services/mixer.service';
import { AssignTarget } from '../../../shared/assign/assign';
import { Fader } from '../../../shared/fader/fader';
import { Knob } from '../../../shared/knob/knob';
import { deckLetter } from '../../../shared/time';
import { LayerKeys } from '../layer-keys/layer-keys';
import { MiniMixer } from '../mini-mixer/mini-mixer';
import { BeatFx } from './beat-fx';
import { ConsoleChannel } from './console-channel';

/**
 * The mixer between the decks of the console, as a mixer is laid out: the channels of the
 * software mixer, their levels on the inside, then the crossfader with the layers to choose from
 * when some decks are not shown, the effects of the mixer once a controller puts them on a deck,
 * and the headphones' mix and level. An external mixer has the faders and the headphones: here are
 * the knobs and the effects if a controller drives them, else the level sent to each deck alone.
 */
@Component({
  selector: 'app-console-mixer',
  templateUrl: './console-mixer.html',
  styleUrl: './console-mixer.scss',
  imports: [BeatFx, ConsoleChannel, Fader, Knob, LayerKeys, MiniMixer, TPipe, AssignTarget],
})
export class ConsoleMixer {
  /** The decks shown, two or four. */
  readonly decks = input.required<number[]>();

  private readonly layers = inject(LayerService);
  protected readonly mixer = inject(MixerService);
  /** The decks whose channel shows the levels of their stems, whatever the layer. */
  protected readonly stemmed = signal<ReadonlySet<number>>(new Set());
  /** Their channels, left to right: of four decks those on the left of the crossfader, A and C,
   * then B and D, the first two in the middle, as on a mixer built for four. */
  protected readonly channels = computed(() => {
    const [a, b, c, d] = this.decks();
    return this.decks().length > 2 ? [c, a, b, d] : this.decks();
  });
  /** Some decks are in a layer not shown. */
  protected readonly layered = computed(() => this.decks().length < this.layers.all().length);
  protected readonly letter = deckLetter;

  protected setStemmed(deck: number, on: boolean) {
    this.stemmed.update((set) => {
      const next = new Set(set);
      if (on) next.add(deck);
      else next.delete(deck);
      return next;
    });
  }
}

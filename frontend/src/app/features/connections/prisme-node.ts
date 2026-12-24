import { Component, computed, inject, input } from '@angular/core';
import { TPipe } from '../../core/i18n/t.pipe';
import { MixerService } from '../../core/services/mixer.service';
import { MixingChoice, RigService } from '../../core/services/rig.service';
import { ConnectionIcon } from './connection-icon';
import { ConnectionMeter } from './connection-meter';
import { ConnectionPort } from './connection-port';
import { ConnectionsBoard } from './connections-board';
import type { NodeView } from './connections-model';

/**
 * Prisme: a line for each deck, from what comes into it on the left. With a mixer of the DJ's
 * the line runs through to where the deck plays, on the right; else into Prisme's mixer, which
 * plays the master and the headphones. Its head says which; the mixer opens its settings.
 */
@Component({
  selector: 'app-prisme-node',
  imports: [ConnectionIcon, ConnectionMeter, ConnectionPort, TPipe],
  templateUrl: './prisme-node.html',
  styleUrl: './prisme-node.scss',
  host: {
    '[class.is-moving]': 'board.dragging() === node().id',
    '[style.transform]': 'transform()',
    '[style.width.px]': 'width()',
  },
})
export class PrismeNode {
  readonly node = input.required<NodeView>();

  protected readonly board = inject(ConnectionsBoard);
  private readonly rig = inject(RigService);
  private readonly mixer = inject(MixerService);

  protected readonly transform = computed(() => {
    const at = this.board.places()[this.node().id];
    return at ? `translate(${at.x}px, ${at.y}px)` : null;
  });
  protected readonly width = computed(() => this.board.size(this.node()).width);
  /** The decks play on outputs of their own, some of them at least. */
  protected readonly through = computed(() => this.board.mixing() !== 'software');
  /** A controller drives the mixer, whose port has its name. */
  protected readonly driven = computed(() => this.node().left.some((p) => p.flow === 'mixer'));
  protected readonly decks = computed(() =>
    Array.from({ length: this.board.decks() }, (_, deck) => deck),
  );
  protected readonly crossfader = computed(() => this.mixer.knobs().crossfader.at);

  protected mix(mixing: MixingChoice) {
    void this.rig.setMixing(mixing);
  }
}

import { Component, computed, inject, input } from '@angular/core';
import { TPipe } from '../../core/i18n/t.pipe';
import { RigService } from '../../core/services/rig.service';
import { ConnectionChoice } from './connection-set';
import { LiveCable, PatchBoard } from './patch-board';
import type { ChannelSpan, LiveSource } from '../../core/models/backend';

/** Which of the pair of inputs it is plugged into the microphone or the aux line takes, for each
 * of its cables. */
@Component({
  selector: 'app-live-drawer',
  imports: [ConnectionChoice, TPipe],
  template: `
    @for (cable of cables(); track $index) {
      <app-connection-choice
        [name]="cable.name ?? ('Input' | t)"
        [choices]="cable.choices"
        [value]="cable.chosen"
        (chosen)="take(cable.live, $event)"
      />
    }
  `,
  styles: ':host { display: block; }',
})
export class LiveDrawer {
  readonly source = input.required<LiveSource>();

  private readonly board = inject(PatchBoard);
  private readonly rig = inject(RigService);

  /** Each cable: the spans of its pair, the one it takes, and the card's name if there are several. */
  protected readonly cables = computed(() => {
    const cables = this.board.live(this.source());
    return cables.map((live) => {
      const from = live.cable.from;
      const card = from.kind === 'input' ? this.board.titleOf(from.device)?.title : undefined;
      return {
        live,
        name: cables.length > 1 ? card : undefined,
        choices: spansOf(live.port).map((span) => ({ id: idOf(span), label: idOf(span) })),
        chosen: idOf(live.taken),
      };
    });
  });

  protected take({ cable, port, taken }: LiveCable, id: string) {
    const span = spansOf(port).find((span) => idOf(span) === id);
    if (!span || id === idOf(taken) || cable.from.kind !== 'input') return;
    void this.rig.rewire({ ...cable, from: { ...cable.from, span } }, cable);
  }
}

/** What can be taken of a port: each of its channels, then both. */
function spansOf({ first, stereo }: ChannelSpan): ChannelSpan[] {
  if (!stereo) return [{ first, stereo }];
  return [
    { first, stereo: false },
    { first: first + 1, stereo: false },
    { first, stereo: true },
  ];
}

/** By the numbers printed on the card. */
function idOf({ first, stereo }: ChannelSpan): string {
  return stereo ? `${first + 1}-${first + 2}` : `${first + 1}`;
}

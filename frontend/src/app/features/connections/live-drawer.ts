import { Component, computed, inject, input } from '@angular/core';
import { TPipe } from '../../core/i18n/t.pipe';
import { RigService } from '../../core/services/rig.service';
import { Choice, ConnectionChoice } from './connection-set';
import { ConnectionsBoard } from './connections-board';
import type { ChannelSpan, LiveSource } from '../../core/models/backend';

/** Which of the pair of inputs it is plugged into the microphone or the aux line takes. */
@Component({
  selector: 'app-live-drawer',
  imports: [ConnectionChoice, TPipe],
  template: `
    <app-connection-choice
      [name]="'Input' | t"
      [choices]="choices()"
      [value]="chosen()"
      (chosen)="take($event)"
    />
  `,
  styles: ':host { display: block; }',
})
export class LiveDrawer {
  readonly source = input.required<LiveSource>();

  private readonly board = inject(ConnectionsBoard);
  private readonly rig = inject(RigService);

  private readonly from = computed(() => {
    const from = this.board.liveCable(this.source())?.from;
    return from?.kind === 'input' ? from : null;
  });
  /** The spans of the pair, by the numbers printed on the card. */
  private readonly spans = computed<ReadonlyMap<string, ChannelSpan>>(() => {
    const from = this.from();
    if (!from) return new Map();
    const first = from.span.first - (from.span.first % 2);
    return new Map([
      [`${first + 1}`, { first, stereo: false }],
      [`${first + 2}`, { first: first + 1, stereo: false }],
      [`${first + 1}-${first + 2}`, { first, stereo: true }],
    ]);
  });
  protected readonly choices = computed<Choice<string>[]>(() =>
    [...this.spans().keys()].map((id) => ({ id, label: id })),
  );
  protected readonly chosen = computed(() => {
    const taken = this.from()?.span;
    const same = (span: ChannelSpan) => span.first === taken?.first && span.stereo === taken.stereo;
    return [...this.spans()].find(([, span]) => same(span))?.[0] ?? '';
  });

  protected take(id: string) {
    const from = this.from();
    const span = this.spans().get(id);
    if (from && span) void this.rig.connect({ ...from, span }, { kind: this.source() });
  }
}

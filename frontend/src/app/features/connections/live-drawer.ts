import { Component, computed, inject, input } from '@angular/core';
import { TPipe } from '../../core/i18n/t.pipe';
import { RigService } from '../../core/services/rig.service';
import { Choice, ConnectionChoice } from './connection-set';
import { PatchBoard } from './patch-board';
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

  private readonly board = inject(PatchBoard);
  private readonly rig = inject(RigService);

  private readonly live = computed(() => this.board.live(this.source()));
  /** The spans of the pair, by the numbers printed on the card. */
  private readonly spans = computed<ReadonlyMap<string, ChannelSpan>>(() => {
    const live = this.live();
    if (!live) return new Map();
    const { first, stereo } = live.port;
    if (!stereo) return new Map([[`${first + 1}`, { first, stereo }]]);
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
    const taken = this.live()?.taken;
    const same = (span: ChannelSpan) => span.first === taken?.first && span.stereo === taken.stereo;
    return [...this.spans()].find(([, span]) => same(span))?.[0] ?? '';
  });

  protected take(id: string) {
    const live = this.live();
    const span = this.spans().get(id);
    if (!live || !span) return;
    void this.rig.connect({ kind: 'input', device: live.device, span }, { kind: this.source() });
  }
}

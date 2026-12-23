import { Component, ElementRef, computed, effect, inject, input, viewChild } from '@angular/core';
import { Channel, invoke } from '@tauri-apps/api/core';
import { errorText } from '../../core/errors';
import { TPipe } from '../../core/i18n/t.pipe';
import { EngineService } from '../../core/services/engine.service';
import { formatSpeed, formatTime } from '../../shared/time';
import { ScopePainter } from './scope-painter';

/** The signal of a deck's record on an oscilloscope, and what the needle reads: how loud, how fast,
 * where on the record. */
@Component({
  selector: 'app-record-scope',
  imports: [TPipe],
  template: `
    <canvas #scope [width]="SIZE" [height]="SIZE"></canvas>
    <dl>
      <dt>{{ 'Level' | t }}</dt>
      <dd class="level"><i [style.width.%]="level()"></i></dd>
      <dt>{{ 'Speed' | t }}</dt>
      <dd class="pr-num">{{ speed() }}</dd>
      <dt>{{ 'Record' | t }}</dt>
      <dd class="pr-num">{{ position() }}</dd>
    </dl>
  `,
  styles: `
    :host {
      display: grid;
      grid-template-columns: auto minmax(0, 1fr);
      align-items: center;
      gap: var(--pr-space-5);
      padding: var(--pr-space-2) 0;
    }
    canvas {
      width: 120px;
      height: 120px;
      background: var(--pr-void);
      border: 1px solid var(--pr-line);
      border-radius: 50%;
    }
    dl {
      display: grid;
      grid-template-columns: auto minmax(0, 1fr);
      align-items: center;
      gap: var(--pr-space-3) var(--pr-space-4);
      margin: 0;
    }
    dt {
      color: var(--pr-text-3);
    }
    dd {
      margin: 0;
      text-align: right;
    }
    .level {
      height: 2px;
      background: var(--pr-line-2);
      i {
        display: block;
        height: 100%;
        background: var(--pr-light);
      }
    }
  `,
})
export class RecordScope {
  readonly deck = input.required<number>();

  private readonly engine = inject(EngineService);
  private readonly canvas = viewChild.required<ElementRef<HTMLCanvasElement>>('scope');
  protected readonly SIZE = 240;

  protected readonly vinyl = computed(() => this.engine.deckStatus(this.deck())?.vinyl ?? null);
  protected readonly level = computed(() => (this.vinyl()?.level ?? 0) * 100);
  protected readonly speed = computed(() => formatSpeed(this.vinyl()?.recordSpeed ?? 0));
  protected readonly position = computed(() => {
    const at = this.vinyl()?.recordPositionS;
    return at == null ? '—' : formatTime(at);
  });

  constructor() {
    effect((onCleanup) => {
      const deck = this.deck();
      const ctx = this.canvas().nativeElement.getContext('2d');
      const painter = new ScopePainter();
      const channel = new Channel<[number, number][]>();
      channel.onmessage = (points) => ctx && painter.draw(ctx, points, this.SIZE);
      invoke('subscribe_scope', { deck, channel }).catch((e) =>
        this.engine.error.set(errorText(e)),
      );
      onCleanup(() => void invoke('unsubscribe_scope', { deck }));
    });
  }
}

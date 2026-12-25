import { Component, computed, inject, input } from '@angular/core';
import { TPipe } from '../../core/i18n/t.pipe';
import { ConnectionIcon } from './connection-icon';
import { ConnectionMeter } from './connection-meter';
import { PatchBoard } from './patch-board';
import { PatchPort } from './patch-port';
import type { NodeView, PortView } from './patch';

/** What a row has at each of its ends. */
interface Row {
  sink: PortView | null;
  source: PortView | null;
}

/**
 * Prisme, or a device: its name, and a row for each of its ports, their dots on its edges; those of
 * Prisme that take on the left, those that play on the right. Moved by its head. One that is away
 * stays with the ports it has cables on, dashed, until it is back or forgotten.
 */
@Component({
  selector: 'app-patch-node',
  imports: [ConnectionIcon, ConnectionMeter, PatchPort, TPipe],
  templateUrl: './patch-node.html',
  styleUrl: './patch-node.scss',
  host: {
    '[class.is-ghost]': 'node().ghost',
    '[class.is-hub]': "node().kind === 'prisme'",
    '[class.is-moving]': 'board.moving() === node().id',
    '[style.transform]': 'transform()',
    '[style.width.px]': 'board.size(node()).width',
  },
})
export class PatchNode {
  readonly node = input.required<NodeView>();

  protected readonly board = inject(PatchBoard);

  protected readonly transform = computed(() => {
    const at = this.board.places()[this.node().id];
    return at ? `translate(${at.x}px, ${at.y}px)` : null;
  });
  protected readonly rows = computed<readonly Row[]>(() => {
    const { sinks, sources } = this.node();
    const length = Math.max(sinks.length, sources.length);
    return Array.from({ length }, (_, at) => ({
      sink: sinks.at(at) ?? null,
      source: sources.at(at) ?? null,
    }));
  });

  /** Lays what the controller usually has and has not yet. */
  protected cable() {
    const { device } = this.node();
    if (device) void this.board.cable(device);
  }

  protected forget() {
    const { device, title } = this.node();
    if (device) void this.board.forget(device, title);
  }
}

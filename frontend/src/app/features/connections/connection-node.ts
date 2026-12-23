import { Component, computed, inject, input } from '@angular/core';
import { TPipe } from '../../core/i18n/t.pipe';
import { ConnectionIcon } from './connection-icon';
import { ConnectionPort } from './connection-port';
import { ConnectionsBoard } from './connections-board';
import type { NodeView } from './connections-model';

/**
 * A node that is not Prisme: a sound card's inputs or outputs, a controller, the computer's own
 * sound, the simulated turntable. Dragged by its head, which opens its settings when pressed; a
 * card that is away stays as it was, dashed, with a key to forget it.
 */
@Component({
  selector: 'app-connection-node',
  imports: [ConnectionIcon, ConnectionPort, TPipe],
  templateUrl: './connection-node.html',
  styleUrl: './connection-node.scss',
  host: {
    '[class.is-ghost]': 'node().ghost',
    '[class.is-moving]': 'board.dragging() === node().id',
    '[style.transform]': 'transform()',
    '[style.width.px]': 'width()',
  },
})
export class ConnectionNode {
  readonly node = input.required<NodeView>();

  protected readonly board = inject(ConnectionsBoard);

  protected readonly transform = computed(() => {
    const at = this.board.places()[this.node().id];
    return at ? `translate(${at.x}px, ${at.y}px)` : null;
  });
  protected readonly width = computed(() => this.board.size(this.node()).width);
  /** The settings of the node are those of its card, or none for what has no card. */
  protected readonly device = computed(() => this.node().device);
  /** A drag just ended: the click that follows it is not a press. */
  private dragged = false;

  protected drag(event: PointerEvent) {
    this.board.dragNode(this.node(), event, (moved) => {
      this.dragged = moved;
      if (moved) setTimeout(() => (this.dragged = false));
    });
  }

  protected open(event?: Event) {
    event?.preventDefault();
    const device = this.device();
    if (!this.dragged && device) this.board.open({ kind: 'device', device });
  }

  protected forget() {
    const { device, title } = this.node();
    if (device) void this.board.forget(device, title);
  }
}

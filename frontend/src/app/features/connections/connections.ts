import {
  Component,
  DestroyRef,
  ElementRef,
  afterNextRender,
  computed,
  inject,
  signal,
  viewChild,
} from '@angular/core';
import { t } from '../../core/i18n/i18n';
import { TPipe } from '../../core/i18n/t.pipe';
import { BACKEND_NAMES } from '../../core/models/audio';
import { PHONE } from '../../core/platform';
import { EngineService } from '../../core/services/engine.service';
import { NavigationService } from '../../core/services/navigation.service';
import { RigService } from '../../core/services/rig.service';
import { SettingsService } from '../../core/services/settings.service';
import { Dismiss, overlay } from '../../shared/overlay';
import { ConnectionDrawer } from './connection-drawer';
import { ConnectionIcon, IconName } from './connection-icon';
import { ConnectionNode } from './connection-node';
import { ConnectionsBoard } from './connections-board';
import { AddEntry } from './connections-model';
import { PrismeNode } from './prisme-node';
import type { SchematicItem } from '../../core/models/backend';

const ITEM_ICONS: Record<SchematicItem, IconName> = {
  booth: 'booth',
  mic: 'mic',
  aux: 'line',
  simulated: 'record',
};

/**
 * The connections: where the sound goes from the turntables and the decks to the speakers and the
 * headphones, as cables between nodes, which the DJ changes by pulling a cable from one port to
 * another. Over the whole window; the settings of what is pressed come in a drawer.
 */
@Component({
  selector: 'app-connections',
  imports: [ConnectionDrawer, ConnectionIcon, ConnectionNode, Dismiss, PrismeNode, TPipe],
  providers: [ConnectionsBoard],
  templateUrl: './connections.html',
  styleUrl: './connections.scss',
  host: {
    '[class.phone]': 'PHONE',
    '[style]': 'vars()',
    role: 'dialog',
    '[attr.aria-label]': 'label()',
    '[attr.aria-busy]': 'board.busy()',
    '(keydown.escape)': 'escape($event)',
  },
})
export class Connections {
  protected readonly PHONE = PHONE;
  protected readonly board = inject(ConnectionsBoard);
  private readonly navigation = inject(NavigationService);
  private readonly rig = inject(RigService);
  private readonly engine = inject(EngineService);
  private readonly settings = inject(SettingsService);
  private readonly canvas = viewChild.required<ElementRef<HTMLElement>>('canvas');

  protected readonly menu = signal(false);
  protected readonly label = computed(() => t('Connections'));
  /** The sizes the styles take from the metrics of the board. */
  protected readonly vars = computed(() => {
    const m = this.board.metrics;
    const px = (n: number) => `${n}px`;
    return {
      '--bx-head': px(m.head),
      '--bx-slot': px(m.slot),
      '--bx-port': px(m.port),
      '--bx-section': px(m.section),
      '--bx-foot': px(m.foot),
      '--bx-ins': px(m.ins),
      '--bx-outs': px(m.outs),
      '--bx-body': px(m.body),
    };
  });
  /** Where an input is asked for, while no card has any: where the cards of the inputs go. */
  protected readonly invite = computed(() => {
    const nodes = this.board.nodes();
    const prisme = nodes.find((n) => n.kind === 'prisme');
    const at = prisme && this.board.places()[prisme.id];
    const none = !PHONE && nodes.every((n) => n.column !== 'left');
    return none && at ? { x: this.board.metrics.margin, y: at.y } : null;
  });

  /** How the audio runs, in a line: its driver, how long a period lasts, whether it broke up. */
  protected readonly health = computed(() => {
    const info = this.settings.info();
    if (!this.engine.audioRunning() || !info) return t('audio stopped');
    const dropouts = this.engine.status()?.health?.overBudget ?? 0;
    return [
      BACKEND_NAMES[info.backend],
      this.settings.period(),
      dropouts === 0
        ? t('no dropouts')
        : dropouts === 1
          ? t('1 dropout')
          : t('{n} dropouts', { n: dropouts }),
    ]
      .filter(Boolean)
      .join(' · ');
  });
  protected readonly broke = computed(() => (this.engine.status()?.health?.overBudget ?? 0) > 0);

  constructor() {
    overlay(
      () => true,
      () => this.close(),
    );
    overlay(
      () => this.board.shown() !== null,
      () => this.board.close(),
    );
    overlay(this.menu, () => this.menu.set(false));
    const destroyed = inject(DestroyRef);
    afterNextRender(() => {
      const element = this.canvas().nativeElement;
      const observer = new ResizeObserver(([entry]) => {
        const { width, height } = entry.contentRect;
        this.board.viewport.set({ width, height });
      });
      observer.observe(element);
      destroyed.onDestroy(() => observer.disconnect());
    });
  }

  protected close() {
    this.navigation.closeConnections();
  }

  /** Escape lets go of a cable held from the keyboard before it leaves the screen. */
  protected escape(event: Event) {
    if (this.board.cancel()) event.stopPropagation();
  }

  protected iconOf(entry: AddEntry): IconName {
    return entry.kind === 'item' ? ITEM_ICONS[entry.item] : 'card';
  }

  protected add(entry: AddEntry) {
    this.menu.set(false);
    if (entry.kind === 'device') void this.rig.add(entry.device);
    else void (entry.added ? this.rig.hide(entry.item) : this.rig.show(entry.item));
  }
}

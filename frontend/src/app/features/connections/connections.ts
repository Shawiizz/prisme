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
import { ConnectionIcon } from './connection-icon';
import { PatchBoard } from './patch-board';
import { DESKTOP, Half, TOUCH } from './patch-geometry';
import { PatchNode } from './patch-node';
import type { Status } from './patch';
import type { CableKind, DriverDevice } from '../../core/models/backend';

/** The cables told apart by their colour. */
const LEGEND: { kind: CableKind; label: () => string }[] = [
  { kind: 'deck', label: () => t('Decks') },
  { kind: 'control', label: () => t('Mixing') },
  { kind: 'master', label: () => t('Master') },
  { kind: 'headphones', label: () => t('Headphones') },
  { kind: 'booth', label: () => t('Booth') },
  { kind: 'live', label: () => t('Microphone, aux') },
  { kind: 'record', label: () => t('Recording') },
];

/** The heights of the cards, the same however wide the screen. */
const METRICS = PHONE ? TOUCH : DESKTOP;

/** The systems with drivers that reach sound cards on their own: ASIO, JACK. */
const OTHER_DRIVERS = !PHONE && !/Mac/.test(navigator.platform);

/**
 * The connections: every device there is, and Prisme between what comes in and what plays; the DJ
 * joins them as they want. Over the whole window; the settings of what is pressed come in a drawer.
 */
@Component({
  selector: 'app-connections',
  imports: [ConnectionDrawer, ConnectionIcon, Dismiss, PatchNode, TPipe],
  providers: [PatchBoard],
  templateUrl: './connections.html',
  styleUrl: './connections.scss',
  host: {
    '[class.phone]': 'PHONE',
    '[class.halved]': 'board.half() !== null',
    '[style]': 'sizes',
    role: 'dialog',
    '[attr.aria-label]': 'label()',
    '[attr.aria-busy]': 'board.busy()',
    '(keydown.escape)': 'escape($event)',
  },
})
export class Connections {
  protected readonly PHONE = PHONE;
  protected readonly OTHER_DRIVERS = OTHER_DRIVERS;
  protected readonly DRIVER_NAMES = BACKEND_NAMES;
  protected readonly board = inject(PatchBoard);
  private readonly navigation = inject(NavigationService);
  private readonly rig = inject(RigService);
  private readonly engine = inject(EngineService);
  private readonly settings = inject(SettingsService);
  private readonly canvas = viewChild.required<ElementRef<HTMLElement>>('canvas');

  /** The pages of a screen too narrow for the three columns. */
  protected readonly halves: { id: Half; label: () => string }[] = [
    { id: 'in', label: () => t('Inputs') },
    { id: 'out', label: () => t('Outputs') },
  ];
  protected readonly menu = signal(false);
  /** The devices only their driver knows, once they are asked for. */
  protected readonly drivers = signal<'looking' | readonly DriverDevice[] | null>(null);
  protected readonly stopped = computed(() => {
    const status = this.engine.status();
    return !!status && (!status.audioRunning || !!status.health?.engineFailed);
  });
  protected readonly status = computed<Status>(() =>
    this.stopped() ? { ok: false, text: t('audio stopped') } : this.board.status(),
  );
  protected readonly label = computed(() => t('Connections'));
  /** The sizes the styles take from the metrics of the board. */
  protected readonly sizes = {
    '--patch-head': `${METRICS.head}px`,
    '--patch-row': `${METRICS.row}px`,
    '--patch-port': `${METRICS.port}px`,
    '--patch-foot': `${METRICS.foot}px`,
  };

  /** The colours there are on the page. */
  protected readonly legend = computed(() => {
    const kinds = new Set(this.board.cables().map((c) => c.kind));
    return LEGEND.filter((key) => kinds.has(key.kind));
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
    overlay(this.menu, () => this.closeMenu());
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

  /** Escape lets go of a cable in hand before it leaves the screen. */
  protected escape(event: Event) {
    if (this.board.drop()) event.stopPropagation();
  }

  protected restart() {
    void this.rig.restart();
  }

  protected closeMenu() {
    this.menu.set(false);
    this.drivers.set(null);
  }

  protected simulate() {
    this.closeMenu();
    void this.rig.simulate(!this.board.simulated());
  }

  /** Asks the drivers for the devices no sound card of the system stands for. */
  protected async lookForDrivers() {
    this.drivers.set('looking');
    const found = await this.rig.driverDevices();
    if (this.menu()) this.drivers.set(found);
  }

  protected addDriver(device: DriverDevice) {
    this.closeMenu();
    void this.rig.addDriver(device);
  }
}

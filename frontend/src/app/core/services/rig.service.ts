import { Injectable, computed, inject, signal } from '@angular/core';
import { invoke } from '@tauri-apps/api/core';
import { errorText } from '../errors';
import { t } from '../i18n/i18n';
import { EngineService } from './engine.service';
import type {
  AudioBackend,
  CableSink,
  CableSource,
  DeviceKey,
  DeviceOffer,
  DeviceSettings,
  DriverDevice,
  NodePosition,
  RigCable,
  Schematic,
  SchematicItem,
} from '../models/backend';

/** How the decks are heard, as the DJ chooses it: `Mixing` also says "some of each". */
export type MixingChoice = 'software' | 'external';

/** What the DJ is asked about a device plugged in: whether it does what it is good for. */
export function offerText({ name, part }: DeviceOffer): string {
  return part === 'inputs'
    ? t('Plug {name} into the decks?', { name })
    : t('Play on {name}?', { name });
}

/** Whether the headphones play on a card that is there and that the audio opens. */
export function headphonesHeard({ cables, problems }: Schematic): boolean {
  return cables.some(({ cable, broken }) => {
    const to = cable?.from.kind === 'headphones' ? cable.to : null;
    return !broken && to?.kind === 'output' && !problems.some((p) => p.device === to.device);
  });
}

/**
 * The connections: the cables between the sound cards, the decks and the mixer, and what is
 * chosen of each card, as the backend keeps them. What it tells of them is the schematic,
 * which the page only draws; every change goes back as the ends of the cables it touches.
 *
 * A change is applied before the backend answers (a live rewire, or the audio restarting with
 * other devices, which takes a moment): another asked meanwhile is let go, not queued, so that a
 * double click does not do the thing twice. What fails is shown as the engine shows its errors.
 */
@Injectable({ providedIn: 'root' })
export class RigService {
  private readonly engine = inject(EngineService);
  private readonly working = signal(false);

  /** The schematic as the backend last told it. */
  readonly schematic = computed<Schematic>(() => this.engine.told().rig);
  /** A change is being applied. */
  readonly busy = this.working.asReadonly();
  /** The headphones play on a card that is there: a preview can be heard. */
  readonly headphones = computed(() => headphonesHeard(this.schematic()));

  connect(from: CableSource, to: CableSink): Promise<boolean> {
    return this.edit(() => this.send('rig_connect', { from, to }));
  }

  disconnect({ from, to }: RigCable): Promise<boolean> {
    return this.edit(() => this.send('rig_disconnect', { from, to }));
  }

  /** `cable` laid first, then `replaced` cut, so that the sound never stops on the way: a cable
   * that cannot be laid leaves the one it was to replace where it is. */
  rewire(cable: RigCable, replaced: RigCable): Promise<boolean> {
    return this.edit(async () => {
      if (!(await this.send('rig_connect', { from: cable.from, to: cable.to }))) return false;
      return this.send('rig_disconnect', { from: replaced.from, to: replaced.to });
    });
  }

  show(item: SchematicItem): Promise<boolean> {
    return this.edit(() => this.send('rig_show', { item }));
  }

  /** `item` taken off, its cables cut. */
  hide(item: SchematicItem): Promise<boolean> {
    return this.edit(() => this.send('rig_hide', { item }));
  }

  /** A device plugged in that nothing is cabled to, put on the schematic: cabled if it is made
   * for DJs. */
  add(device: DeviceKey): Promise<boolean> {
    return this.edit(() => this.send('rig_add', { device }));
  }

  setMixing(mixing: MixingChoice): Promise<boolean> {
    return this.edit(() => this.send('rig_set_mixing', { mixing }));
  }

  /** `device` brought in for what the DJ was asked about: the sound, or the inputs of the decks. */
  adopt(device: DeviceKey): Promise<boolean> {
    return this.edit(() => this.send('rig_adopt', { device }));
  }

  /** `device` left out of the wiring that is laid by itself. */
  decline(device: DeviceKey): Promise<boolean> {
    return this.edit(() => this.send('rig_decline', { device }));
  }

  /** `device` forgotten: its cables, its choices and its name. */
  forget(device: DeviceKey): Promise<boolean> {
    return this.edit(() => this.send('rig_forget', { device }));
  }

  /** The devices only their driver knows (ASIO, JACK): none, and the error shown, if they cannot
   * be asked. */
  async driverDevices(): Promise<readonly DriverDevice[]> {
    try {
      return await invoke<DriverDevice[]>('rig_driver_devices');
    } catch (e) {
      this.engine.error.set(errorText(e));
      return [];
    }
  }

  /** One of them put on the schematic, for the DJ to cable. */
  addDriver(device: DriverDevice): Promise<boolean> {
    return this.edit(() => this.send('rig_add_driver', { device }));
  }

  /** The audio started again as it is cabled, after it stopped or failed. */
  restart(): Promise<boolean> {
    return this.edit(() => this.send('restart_audio', {}));
  }

  /** Every cable cut and laid again by itself, the cards back in their places. */
  reset(): Promise<boolean> {
    return this.edit(() => this.send('rig_reset', {}));
  }

  /** Where the DJ put a node, in px of the canvas. */
  place(node: string, { x, y }: NodePosition): Promise<boolean> {
    return this.send('rig_move', { node, x, y });
  }

  /** What the settings of `device` offer. */
  device(device: DeviceKey): Promise<DeviceSettings> {
    return invoke<DeviceSettings>('rig_device', { device });
  }

  /** The driver `device` is reached by, `null` for the best. */
  setDriver(device: DeviceKey, driver: AudioBackend | null): Promise<boolean> {
    return this.edit(() => this.send('rig_set_driver', { device, driver }));
  }

  /** The period asked of its driver, in frames, `null` for the driver's own. */
  setBuffer(device: DeviceKey, frames: number | null): Promise<boolean> {
    return this.edit(() => this.send('rig_set_buffer', { device, frames }));
  }

  private send(command: string, args: Record<string, unknown>): Promise<boolean> {
    return this.engine.call(command, args);
  }

  /** Does `change` unless another is being applied: then it is not done. */
  private async edit(change: () => Promise<boolean>): Promise<boolean> {
    if (this.working()) return false;
    this.working.set(true);
    try {
      return await change();
    } finally {
      this.working.set(false);
    }
  }
}

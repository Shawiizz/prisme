import { Injectable, Injector, effect, inject, untracked } from '@angular/core';
import { listen } from '@tauri-apps/api/event';
import { EngineService } from './engine.service';
import { NavigationService } from './navigation.service';
import { RigService, offerText } from './rig.service';
import { Notice, NoticeService } from '../../shared/notice/notice';
import { t } from '../i18n/i18n';
import type { DeviceKey, DeviceOffer } from '../models/backend';

/**
 * Tells the DJ, where it shows, what happened to the sound card out of sight: the card held by
 * another program, and taken back once it lets go; the sound gone to a device just plugged in; a
 * device that would do better than what is there, which the DJ is asked about (on the connections
 * screen it is asked there).
 */
@Injectable({ providedIn: 'root' })
export class SoundCardNoticesService {
  private readonly engine = inject(EngineService);
  private readonly notices = inject(NoticeService);
  private readonly navigation = inject(NavigationService);
  private readonly rig = inject(RigService);
  private readonly injector = inject(Injector);
  /** The question put to the DJ, and the device it is about. */
  private asking: { device: DeviceKey; notice: Notice } | null = null;

  start() {
    let held: string | null = null;
    effect(
      () => {
        const { busy, info } = this.engine.told().audio;
        const playing = info?.device ?? '';
        untracked(() => {
          if (busy && busy !== held) this.tellHeld(busy, playing);
          else if (!busy && held) this.tellFree(held);
        });
        held = busy;
      },
      { injector: this.injector },
    );
    effect(
      () => {
        const [first] = this.rig.schematic().offers;
        const away = !this.navigation.connections();
        untracked(() => this.ask(away ? first : undefined));
      },
      { injector: this.injector },
    );
    void listen<string>('sound-moved', ({ payload }) => this.tellMoved(payload));
  }

  private tellHeld(card: string, playing: string) {
    this.notices.show({
      text: t('{model} is used by another program', { model: card }),
      detail: t(
        'Another DJ program may hold it: close it, Prisme takes the card back by itself. Meanwhile the sound plays on {device}.',
        { device: playing },
      ),
      warning: true,
      stays: true,
    });
  }

  private tellFree(card: string) {
    this.notices.show({
      text: t('{card} is free', { card }),
      detail: t('The sound plays on it again.'),
      prominent: true,
    });
  }

  private tellMoved(device: string) {
    this.notices.show({ text: t('The sound plays on {device}', { device }), prominent: true });
  }

  /** Asks whether `device` does what it is offered for; none: the question put goes. */
  private ask(device: DeviceOffer | undefined) {
    const shown = this.asking !== null && this.notices.shown() === this.asking.notice;
    if (!device) {
      if (shown) this.notices.close();
      this.asking = null;
      return;
    }
    if (shown && this.asking?.device === device.key) return;
    const notice: Notice = {
      text: offerText(device),
      stays: true,
      prominent: true,
      actions: [
        { label: t('Yes'), run: () => void this.rig.adopt(device.key) },
        { label: t('No'), run: () => void this.rig.decline(device.key) },
      ],
    };
    this.asking = { device: device.key, notice };
    this.notices.show(notice);
  }
}

import { Injectable, Injector, effect, inject, untracked } from '@angular/core';
import { EngineService } from './engine.service';
import { NoticeService } from '../../shared/notice/notice';
import { t } from '../i18n/i18n';

/**
 * Tells the DJ, where it shows, what happened to a sound card out of sight: held by another program,
 * and taken back once it lets go.
 */
@Injectable({ providedIn: 'root' })
export class SoundCardNoticesService {
  private readonly engine = inject(EngineService);
  private readonly notices = inject(NoticeService);
  private readonly injector = inject(Injector);

  start() {
    let held: string | null = null;
    effect(
      () => {
        const { busy } = this.engine.told().audio;
        untracked(() => {
          if (busy && busy !== held) this.tellHeld(busy);
          else if (!busy && held) this.tellFree(held);
        });
        held = busy;
      },
      { injector: this.injector },
    );
  }

  private tellHeld(card: string) {
    this.notices.show({
      text: t('{model} is used by another program', { model: card }),
      detail: t('Another DJ program may hold it: close it, Prisme takes the card back by itself.'),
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
}

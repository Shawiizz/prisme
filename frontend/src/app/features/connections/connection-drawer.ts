import { Component, ElementRef, afterNextRender, computed, inject, input } from '@angular/core';
import { t } from '../../core/i18n/i18n';
import { TPipe } from '../../core/i18n/t.pipe';
import { deckLetter } from '../../shared/time';
import { ConnectionIcon } from './connection-icon';
import { PatchBoard } from './patch-board';
import { DeckDrawer } from './deck-drawer';
import { DeviceDrawer } from './device-drawer';
import { LiveDrawer } from './live-drawer';
import { MixerDrawer } from './mixer-drawer';
import type { Drawer } from './patch';

/**
 * The settings of what was pressed, in a drawer at the right of the schematic: a card, the
 * mixer, a deck, the microphone or the aux line.
 */
@Component({
  selector: 'app-connection-drawer',
  imports: [ConnectionIcon, DeckDrawer, DeviceDrawer, LiveDrawer, MixerDrawer, TPipe],
  templateUrl: './connection-drawer.html',
  styleUrl: './connection-drawer.scss',
  host: { role: 'dialog', '[attr.aria-label]': 'titles().title' },
})
export class ConnectionDrawer {
  readonly drawer = input.required<Drawer>();

  protected readonly board = inject(PatchBoard);

  protected readonly titles = computed(() => {
    const drawer = this.drawer();
    switch (drawer.kind) {
      case 'device':
        return this.board.titleOf(drawer.device) ?? { title: '', note: null };
      case 'mixer':
        return { title: t('Mixing'), note: null };
      case 'deck':
        return { title: t('Deck {deck}', { deck: deckLetter(drawer.deck) }), note: null };
      case 'live':
        return { title: drawer.source === 'mic' ? t('Microphone') : t('Aux line'), note: null };
    }
  });
  constructor() {
    const host: HTMLElement = inject(ElementRef).nativeElement;
    afterNextRender(() => host.querySelector<HTMLElement>('.done')?.focus({ preventScroll: true }));
  }
}

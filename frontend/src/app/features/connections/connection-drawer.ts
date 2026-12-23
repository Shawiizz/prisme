import { Component, ElementRef, afterNextRender, computed, inject, input } from '@angular/core';
import { t } from '../../core/i18n/i18n';
import { TPipe } from '../../core/i18n/t.pipe';
import { deckLetter } from '../../shared/time';
import { ConnectionIcon } from './connection-icon';
import { ConnectionsBoard, Drawer } from './connections-board';
import { DeckDrawer } from './deck-drawer';
import { DeviceDrawer } from './device-drawer';
import { LiveDrawer } from './live-drawer';
import { MixerDrawer } from './mixer-drawer';

/**
 * The settings of what was pressed, in a drawer at the right of the schematic: a card, the
 * mixer, a deck, the microphone or the aux line. A card that is away can be forgotten from it.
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

  protected readonly board = inject(ConnectionsBoard);

  /** The node of the card the drawer is of. */
  private readonly node = computed(() => {
    const drawer = this.drawer();
    return drawer.kind === 'device'
      ? (this.board.nodes().find((n) => n.device === drawer.device) ?? null)
      : null;
  });
  protected readonly titles = computed(() => {
    const drawer = this.drawer();
    switch (drawer.kind) {
      case 'device':
        return { title: this.node()?.title ?? '', subtitle: this.node()?.about ?? null };
      case 'mixer':
        return {
          title: t('Mixer'),
          subtitle:
            this.board.mixing() === 'external' ? t('External mixing') : t('Mixing by Prisme'),
        };
      case 'deck':
        return { title: t('Deck {deck}', { deck: deckLetter(drawer.deck) }), subtitle: null };
      case 'live':
        return {
          title: drawer.source === 'mic' ? t('Microphone') : t('Aux line'),
          subtitle: null,
        };
    }
  });
  /** A card that is away can only be forgotten. */
  protected readonly away = computed(() => this.node()?.ghost ?? false);

  constructor() {
    const host: HTMLElement = inject(ElementRef).nativeElement;
    afterNextRender(() => host.querySelector<HTMLElement>('.done')?.focus({ preventScroll: true }));
  }

  protected forget() {
    const node = this.node();
    if (node?.device) void this.board.forget(node.device, node.title);
  }
}

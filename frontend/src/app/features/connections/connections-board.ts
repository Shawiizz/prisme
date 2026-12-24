import { Injectable, computed, inject, signal } from '@angular/core';
import { t } from '../../core/i18n/i18n';
import { PHONE } from '../../core/platform';
import { RigService } from '../../core/services/rig.service';
import { ConfirmService } from '../../shared/confirm/confirm';
import { NoticeService } from '../../shared/notice/notice';
import type { DeviceKey, LiveSource, NodePosition, RigCable } from '../../core/models/backend';
import {
  DESKTOP,
  Metrics,
  Point,
  Size,
  TOUCH,
  cableMiddle,
  cablePath,
  dragged,
  placeNodes,
  portOffset,
  sizeOf,
  worldSize,
} from './connections-layout';
import { NodeView, PortView, buildView, mixers } from './connections-model';
import { Pull, beginPull, cableName, dropOutcome, soleCable, staysAt } from './connections-pull';

/** What the side drawer shows the settings of. */
export type Drawer =
  | { kind: 'device'; device: DeviceKey }
  | { kind: 'mixer' }
  | { kind: 'deck'; deck: number }
  | { kind: 'live'; source: LiveSource };

/** A cable held: by a pointer, or armed from the keyboard until a port is chosen. */
interface Held {
  pull: Pull;
  /** Where the pointer is on the canvas; none from the keyboard. */
  pointer: Point | null;
  /** The target under it. */
  hover: string | null;
  keyboard: boolean;
}

/** A node put elsewhere than where the schematic has it, until the schematic tells it moved. */
interface Placed {
  at: Point;
  was: NodePosition | null;
}

/** How far a press must move before it holds a cable or drags a node: less is a click. */
const SLOP = 4;
const SLOP_TOUCH = 8;

const slopOf = (event: PointerEvent) => (event.pointerType === 'touch' ? SLOP_TOUCH : SLOP);

function samePosition(a: NodePosition | null, b: NodePosition | null): boolean {
  return a === b || (!!a && !!b && a.x === b.x && a.y === b.y);
}

/**
 * What the connections screen draws and does with the pointer and the keys, for the nodes and
 * ports of the screen to share: the schematic laid out, the cable held, the node dragged, the
 * drawer open. Provided by the screen itself.
 */
@Injectable()
export class ConnectionsBoard {
  private readonly rig = inject(RigService);
  private readonly notices = inject(NoticeService);
  private readonly confirm = inject(ConfirmService);

  readonly metrics: Metrics = PHONE ? TOUCH : DESKTOP;
  /** The room the canvas has, once it is known. */
  readonly viewport = signal<Size | null>(null);
  readonly drawer = signal<Drawer | null>(null);
  /** The node the pointer is dragging. */
  readonly dragging = signal<string | null>(null);

  /** A change is being applied: what is pressed meanwhile is let go. */
  readonly busy = this.rig.busy;
  readonly mixing = computed(() => this.rig.schematic().mixing);
  /** Who may mix, where the DJ has a say in it. */
  readonly mixers = computed(() =>
    this.rig.schematic().mayMixOutside ? mixers(this.rig.schematic()) : null,
  );
  /** The device plugged in that the DJ is asked about. */
  readonly offer = computed(() => this.rig.schematic().offers.at(0) ?? null);
  readonly decks = computed(() => this.rig.schematic().decks);
  private readonly view = computed(() => buildView(this.rig.schematic()));
  readonly nodes = computed(() => this.view().nodes);
  readonly status = computed(() => this.view().status);
  readonly menu = computed(() => this.view().menu);

  private readonly held = signal<Held | null>(null);
  private readonly placed = signal<Readonly<Record<string, Placed>>>({});
  /** The ports by their ids, with the node each is on. */
  private readonly ports = computed(
    () =>
      new Map(
        this.nodes().flatMap((node) =>
          [...node.left, ...node.right].map((port) => [port.id, { node, port }] as const),
        ),
      ),
  );

  /** What each node lies at: where the DJ dragged it, else where the schematic has it, else
   * where its column puts it. */
  readonly places = computed<Readonly<Record<string, Point>>>(() => {
    const viewport = this.viewport();
    if (!viewport) return {};
    const places = placeNodes(this.nodes(), viewport, this.metrics);
    const placed = this.placed();
    for (const node of this.nodes()) {
      const put = placed[node.id];
      if (put && samePosition(put.was, node.position)) places[node.id] = put.at;
    }
    return places;
  });

  readonly world = computed<Size | null>(() => {
    const viewport = this.viewport();
    return viewport ? worldSize(this.nodes(), this.places(), viewport, this.metrics) : null;
  });

  /** The ports a cable held can be dropped on. */
  readonly targets = computed<ReadonlySet<string>>(() => new Set(this.held()?.pull.targets ?? []));
  /** The target under the pointer. */
  readonly hover = computed(() => this.held()?.hover ?? null);
  /** The end of a cable picked up, which is in hand. */
  readonly lifted = computed(() => {
    const pull = this.held()?.pull;
    return pull?.lifted ? pull.grabbed : null;
  });
  /** A cable is held from the keyboard, from this port. */
  readonly armed = computed(() => {
    const held = this.held();
    return held?.keyboard ? held.pull.grabbed : null;
  });
  readonly holding = computed(() => this.held() !== null);

  /** The cables drawn, but the one in hand. */
  readonly cables = computed(() => {
    const lifted = this.held()?.pull.lifted?.id;
    return this.view().cables.flatMap((cable) => {
      const from = this.point(cable.from);
      const to = this.point(cable.to);
      return from && to && cable.id !== lifted
        ? [{ ...cable, d: cablePath(from, to), middle: cableMiddle(from, to) }]
        : [];
    });
  });

  /** The cable the pointer holds, from the end that stays to the pointer or the port it is over. */
  readonly heldCable = computed(() => {
    const held = this.held();
    const ports = this.ports();
    const grabbed = held && ports.get(held.pull.grabbed)?.port;
    const anchor = held && ports.get(held.pull.anchor)?.port;
    if (!held?.pointer || !grabbed || !anchor) return null;
    const onto = held.hover ? ports.get(held.hover)?.port : undefined;
    const stays = onto && staysAt(grabbed.flow, onto.flow) === 'grabbed' ? grabbed : anchor;
    const from = this.point(stays.id);
    if (!from) return null;
    const end = (held.hover && this.point(held.hover)) || held.pointer;
    return {
      d: stays.flow === 'source' ? cablePath(from, end) : cablePath(end, from),
      kind: held.pull.lifted?.kind ?? stays.kind ?? stays.carries,
    };
  });

  /** Where `port` lies on the canvas. */
  point(port: string): Point | null {
    const found = this.ports().get(port);
    const at = found && this.places()[found.node.id];
    const offset = found && portOffset(found.node, port, this.metrics);
    return at && offset ? { x: at.x + offset.x, y: at.y + offset.y } : null;
  }

  size(node: NodeView): Size {
    return sizeOf(node, this.metrics);
  }

  /** The drawer that has something to show: its device is still on the schematic, its deck is
   * one of those there are, something is still plugged into its live source. */
  readonly shown = computed(() => {
    const drawer = this.drawer();
    if (drawer?.kind === 'device') {
      return this.nodes().some((n) => n.device === drawer.device) ? drawer : null;
    }
    if (drawer?.kind === 'live') return this.liveCable(drawer.source) ? drawer : null;
    return drawer?.kind === 'deck' && drawer.deck >= this.decks() ? null : drawer;
  });

  /** The cable plugged into a live source of the mixer. */
  liveCable(source: LiveSource): RigCable | null {
    return this.rig.schematic().cables.find((c) => c.cable?.to.kind === source)?.cable ?? null;
  }

  open(drawer: Drawer) {
    this.drawer.set(drawer);
  }

  close() {
    this.drawer.set(null);
  }

  /** A press on a port: a cable held once the pointer has gone a few pixels, laid or moved where
   * it is dropped on a port it can go to, cut where it is dropped on nothing. */
  press(port: PortView, event: PointerEvent) {
    if (event.button !== 0 || this.held() || this.busy()) return;
    const pull = beginPull(this.rig.schematic(), port.id);
    if (!pull) return;
    const dot = event.currentTarget as HTMLElement;
    const world = dot.closest<HTMLElement>('.world');
    if (!world) return;
    event.preventDefault();
    dot.setPointerCapture(event.pointerId);
    const origin: Point = { x: event.clientX, y: event.clientY };
    const slop = slopOf(event);
    let live = false;
    const over = (e: PointerEvent) => this.portAt(e, pull);
    const move = (e: PointerEvent) => {
      if (!live && Math.hypot(e.clientX - origin.x, e.clientY - origin.y) < slop) return;
      live = true;
      const box = world.getBoundingClientRect();
      this.held.set({
        pull,
        pointer: { x: e.clientX - box.left, y: e.clientY - box.top },
        hover: over(e),
        keyboard: false,
      });
    };
    const end = (e: PointerEvent, letGo: boolean) => {
      dot.removeEventListener('pointermove', move);
      dot.removeEventListener('pointerup', up);
      dot.removeEventListener('pointercancel', cancel);
      if (!live) return;
      this.held.set(null);
      if (letGo) void this.drop(pull, over(e));
    };
    const up = (e: PointerEvent) => end(e, true);
    const cancel = (e: PointerEvent) => end(e, false);
    dot.addEventListener('pointermove', move);
    dot.addEventListener('pointerup', up);
    dot.addEventListener('pointercancel', cancel);
  }

  /** The port under the pointer if the cable held can be dropped on it. */
  private portAt(event: PointerEvent, pull: Pull): string | null {
    const under = document.elementFromPoint(event.clientX, event.clientY);
    const id = under?.closest<HTMLElement>('[data-port]')?.dataset['port'] ?? null;
    return id !== null && pull.targets.includes(id) ? id : null;
  }

  /** Enter or Space on a port: the cable of it is held, and the next port chosen takes it; on
   * the port it is held from, it is let go. */
  activate(port: PortView) {
    if (this.busy()) return;
    const held = this.held();
    if (!held) {
      const pull = beginPull(this.rig.schematic(), port.id);
      if (pull) this.held.set({ pull, pointer: null, hover: null, keyboard: true });
    } else if (held.keyboard) {
      if (port.id === held.pull.grabbed) this.held.set(null);
      else if (held.pull.targets.includes(port.id)) {
        this.held.set(null);
        void this.drop(held.pull, port.id);
      }
    }
  }

  /** Delete on a port: the cable that is alone on it is cut, or the one held. */
  cut(port: PortView) {
    if (this.busy()) return;
    const held = this.held();
    if (held?.keyboard) {
      this.held.set(null);
      void this.drop(held.pull, null);
      return;
    }
    const cable = soleCable(this.rig.schematic(), port.id);
    if (cable) void this.cutCable(cable.id);
  }

  /** Escape: a cable held is let go where it was. Whether there was one. */
  cancel(): boolean {
    if (!this.held()) return false;
    this.held.set(null);
    return true;
  }

  private async drop(pull: Pull, target: string | null) {
    const schematic = this.rig.schematic();
    const outcome = dropOutcome(schematic, pull, target);
    if (outcome.kind === 'connect') {
      if (outcome.replaced) await this.rig.rewire(outcome.cable, outcome.replaced);
      else await this.rig.connect(outcome.cable.from, outcome.cable.to);
    } else if (outcome.kind === 'cut' && pull.lifted) {
      await this.cutCable(pull.lifted.id);
    }
  }

  /** The answer to the question about the device offered: it does what it is offered for, or it
   * is left. */
  answer(yes: boolean) {
    const device = this.offer();
    if (device) void (yes ? this.rig.adopt(device.key) : this.rig.decline(device.key));
  }

  /** `device` forgotten once the DJ is sure: its cables and its settings go with it. */
  async forget(device: DeviceKey, name: string) {
    const sure = await this.confirm.ask({
      title: t('Forget {name}?', { name }),
      detail: t(
        'Its cables and its settings are removed. It comes back as a new card the next time it is plugged in.',
      ),
      confirm: t('Forget'),
      cancel: t('Cancel'),
    });
    if (!sure) return;
    this.close();
    await this.rig.forget(device);
  }

  /** Every cable cut and laid again, once the DJ is sure. */
  async tidy() {
    const sure = await this.confirm.ask({
      title: t('Cable everything again?'),
      detail: t('Every cable is cut and laid again by itself, the cards back in their places.'),
      confirm: t('Cable again'),
      cancel: t('Cancel'),
    });
    if (sure) await this.rig.reset();
  }

  /** The cable `id` cut, with a word that gives it back. */
  async cutCable(id: string) {
    const schematic = this.rig.schematic();
    const cable = schematic.cables.find((c) => c.id === id);
    if (!cable?.cable) return;
    const rig = cable.cable;
    if (!(await this.rig.disconnect(rig))) return;
    this.notices.show({
      text: t('Cable {name} cut', { name: cableName(schematic, cable) }),
      actions: [{ label: t('Undo'), run: () => void this.rig.connect(rig.from, rig.to) }],
    });
  }

  /** A press on the head of a node, but on a key of it: the node follows the pointer once that
   * has gone a few pixels, and stays where it is let go. `ended` is told whether it moved, to
   * hold back the click. */
  dragNode(node: NodeView, event: PointerEvent, ended?: (moved: boolean) => void) {
    const from = this.places()[node.id];
    if (event.button !== 0 || !from || (event.target as Element | null)?.closest('button')) return;
    const head = event.currentTarget as HTMLElement;
    head.setPointerCapture(event.pointerId);
    const start: Point = { x: event.clientX, y: event.clientY };
    const slop = slopOf(event);
    let live = false;
    const at = (e: PointerEvent) => dragged(from, start, { x: e.clientX, y: e.clientY });
    const place = (to: Point) =>
      this.placed.update((all) => ({ ...all, [node.id]: { at: to, was: node.position } }));
    const move = (e: PointerEvent) => {
      if (!live && Math.hypot(e.clientX - start.x, e.clientY - start.y) < slop) return;
      live = true;
      this.dragging.set(node.id);
      place(at(e));
    };
    const end = (e: PointerEvent, letGo: boolean) => {
      head.removeEventListener('pointermove', move);
      head.removeEventListener('pointerup', up);
      head.removeEventListener('pointercancel', cancel);
      this.dragging.set(null);
      ended?.(live);
      if (!live) return;
      if (letGo) void this.settle(node, at(e));
      else this.unplace(node.id);
    };
    const up = (e: PointerEvent) => end(e, true);
    const cancel = (e: PointerEvent) => end(e, false);
    head.addEventListener('pointermove', move);
    head.addEventListener('pointerup', up);
    head.addEventListener('pointercancel', cancel);
  }

  /** `node` kept where it was let go: back where it was if the backend refuses. */
  private async settle(node: NodeView, to: Point) {
    if (!(await this.rig.place(node.id, to))) this.unplace(node.id);
  }

  private unplace(node: string) {
    this.placed.update(({ [node]: _, ...rest }) => rest);
  }
}

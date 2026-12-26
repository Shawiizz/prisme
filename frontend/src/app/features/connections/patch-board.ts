import { Injectable, computed, inject, signal, untracked } from '@angular/core';
import { t } from '../../core/i18n/i18n';
import { PHONE } from '../../core/platform';
import { RigService } from '../../core/services/rig.service';
import { ConfirmService } from '../../shared/confirm/confirm';
import { NoticeService } from '../../shared/notice/notice';
import type { ChannelSpan, DeviceKey, LiveSource, RigCable } from '../../core/models/backend';
import {
  DESKTOP,
  HALVES_UNDER,
  Half,
  Metrics,
  Point,
  Size,
  TOUCH,
  cablePath,
  dotOf,
  halfOf,
  halved,
  placeNodes,
  sizeOf,
  throughPath,
  worldOf,
} from './patch-geometry';
import {
  CableView,
  Drawer,
  NodeView,
  PortView,
  joining,
  portIndex,
  statusOf,
  viewOf,
} from './patch';

/** A cable into a live source of the mixer: the channels of its port, those it takes of them. */
export interface LiveCable {
  cable: RigCable;
  port: ChannelSpan;
  taken: ChannelSpan;
}

/** A cable in hand, by one of its ends. */
interface Held {
  /** The port its other end is on. */
  from: PortView;
  /** The port it was taken from: put back there, nothing changes. */
  home: string;
  /** The cable picked up, if it is no new one. */
  picked: CableView | null;
  targets: ReadonlySet<string>;
  /** Where the pointer has it; none from the keyboard. */
  pointer: Point | null;
  /** The port under it, of those it can go to. */
  over: string | null;
}

/** What the pointer is doing since it was pressed. */
type Gesture = { start: Point; moved: boolean } & (
  { kind: 'cable' } | { kind: 'node'; node: NodeView; at: Point }
);

/** How far a press goes before it drags: less is a click. */
const SLOP = PHONE ? 8 : 4;

/** The id the element under `target` bears as `data-<name>`, itself or one around it. */
function idAt(target: EventTarget | null, name: string): string | null {
  const element = target instanceof Element ? target : null;
  return element?.closest<HTMLElement>(`[data-${name}]`)?.dataset[name] ?? null;
}

/**
 * The connections as the DJ handles them: a cable taken from a port, by dragging it or by a press
 * on one port then on another, the same from the keyboard; the cards moved about; what is pointed
 * at, and the settings open. Provided by the page itself.
 */
@Injectable()
export class PatchBoard {
  private readonly rig = inject(RigService);
  private readonly notices = inject(NoticeService);
  private readonly confirm = inject(ConfirmService);

  /** The room the canvas has, once it is known. */
  readonly viewport = signal<Size | null>(null);
  /** The half of the columns chosen, on a screen too narrow for the three; what plays first while
   * nothing goes there. */
  private readonly chosen = signal<Half | null>(null);
  readonly half = computed<Half | null>(() => {
    const viewport = this.viewport();
    if (!PHONE || !viewport || viewport.width >= HALVES_UNDER) return null;
    return this.chosen() ?? (untracked(this.status).ok ? 'in' : 'out');
  });
  readonly metrics = computed<Metrics>(() => {
    const m = PHONE ? TOUCH : DESKTOP;
    return this.half() === null ? m : halved(m, this.viewport()!.width);
  });
  readonly busy = this.rig.busy;
  readonly status = computed(() => statusOf(this.rig.schematic()));
  readonly mixedOutside = computed(() => this.rig.schematic().mixedOutside);
  readonly simulated = computed(() => this.view().nodes.some((n) => n.kind === 'simulated'));

  private readonly view = computed(() => viewOf(this.rig.schematic()));
  readonly nodes = computed(() => {
    const half = this.half();
    return half === null ? this.view().nodes : halfOf(this.view().nodes, half);
  });
  private readonly ports = computed(
    () =>
      new Map(
        this.nodes().flatMap((node) =>
          [...node.sinks, ...node.sources].map((port) => [port.id, { node, port }] as const),
        ),
      ),
  );

  private readonly drawer = signal<Drawer | null>(null);
  private readonly held = signal<Held | null>(null);
  private readonly pointed = signal<{ port: string } | { cable: string } | null>(null);
  /** Where the DJ put nodes since the page opened. */
  private readonly put = signal<Readonly<Record<string, Point>>>({});
  readonly moving = signal<string | null>(null);
  private gesture: Gesture | null = null;

  readonly places = computed<Readonly<Record<string, Point>>>(() => {
    const viewport = this.viewport();
    if (!viewport) return {};
    const half = this.half();
    const placed = placeNodes(this.nodes(), viewport, this.metrics(), half);
    return half === null ? { ...placed, ...this.put() } : placed;
  });
  readonly world = computed(() => {
    const viewport = this.viewport();
    return viewport ? worldOf(this.nodes(), this.places(), viewport, this.metrics()) : null;
  });
  /** Some node is elsewhere than in its column. */
  readonly untidy = computed(
    () =>
      this.half() === null &&
      (Object.keys(this.put()).length > 0 || this.nodes().some((n) => n.position !== null)),
  );

  readonly holding = computed(() => this.held() !== null);
  readonly targets = computed<ReadonlySet<string>>(() => this.held()?.targets ?? new Set());
  readonly over = computed(() => this.held()?.over ?? null);
  /** The port the cable in hand is on. */
  readonly anchor = computed(() => this.held()?.from.id ?? null);

  /** The cables, but the one picked up: those pointed at, or on the port pointed at, over the
   * others, which cross them without taking the pointer from them on its way to what cuts them. */
  readonly cables = computed(() => {
    const picked = this.held()?.picked?.id;
    const pointed = this.pointed();
    const lit = (c: CableView) =>
      pointed !== null &&
      ('cable' in pointed ? c.id === pointed.cable : [c.from, c.to].includes(pointed.port));
    const all = this.view().cables.filter((c) => c.id !== picked);
    const some = all.some(lit);
    const places = this.places();
    const hub = this.nodes().find((n) => n.kind === 'prisme');
    const hubs = new Set([...(hub?.sinks ?? []), ...(hub?.sources ?? [])].map((p) => p.id));
    return all
      .sort((a, b) => Number(lit(a)) - Number(lit(b)))
      .flatMap((cable) => {
        const [from, to] = [this.dot(cable.from), this.dot(cable.to)];
        if (!from || !to) return [];
        const through = hub && places[hub.id] && !hubs.has(cable.from) && !hubs.has(cable.to);
        const drawn = through
          ? throughPath(from, to, places[hub.id], sizeOf(hub, this.metrics()))
          : {
              path: cablePath(from, to),
              middle: { x: (from.x + to.x) / 2, y: (from.y + to.y) / 2 },
            };
        return [
          {
            ...cable,
            ...drawn,
            lit: lit(cable),
            dim: some && !lit(cable),
          },
        ];
      });
  });

  /** The cable in hand, from the port it is on to the pointer, or to the port it is over. */
  readonly inHand = computed(() => {
    const held = this.held();
    const from = held && this.dot(held.from.id);
    const end = held && ((held.over && this.dot(held.over)) ?? held.pointer);
    if (!held || !from || !end) return null;
    return {
      path: held.from.flow === 'source' ? cablePath(from, end) : cablePath(end, from),
      kind: held.picked?.kind ?? held.from.kind,
    };
  });

  /** The settings open, while what they are of is there. */
  readonly shown = computed(() => {
    const drawer = this.drawer();
    switch (drawer?.kind) {
      case 'device':
        return this.titleOf(drawer.device) === null ? null : drawer;
      case 'deck':
        return drawer.deck < this.rig.schematic().decks ? drawer : null;
      case 'live':
        return this.live(drawer.source).length ? drawer : null;
      default:
        return drawer;
    }
  });

  size(node: NodeView): Size {
    return sizeOf(node, this.metrics());
  }

  private dot(port: string): Point | null {
    const found = this.ports().get(port);
    const at = found && this.places()[found.node.id];
    const dot = found && dotOf(found.node, port, this.metrics());
    return at && dot ? { x: at.x + dot.x, y: at.y + dot.y } : null;
  }

  /** What `device` is called on the page, with its card or what it is; `null` if it is not there. */
  titleOf(device: DeviceKey): { title: string; note: string | null } | null {
    const { nodes } = this.view();
    const node = nodes.find((n) => n.device === device);
    if (node) return { title: node.title, note: null };
    for (const port of nodes.flatMap((n) => [...n.sinks, ...n.sources])) {
      const { opens } = port;
      if (opens?.kind === 'device' && opens.device === device) {
        return { title: port.title, note: port.note };
      }
    }
    return null;
  }

  /** What is plugged into a live source of the mixer, by each of its cables: the channels of the
   * port, those it takes of them. */
  live(source: LiveSource): LiveCable[] {
    const schematic = this.rig.schematic();
    const ports = portIndex(schematic);
    return schematic.cables.flatMap(({ cable, from }) => {
      const end = ports.get(from)?.port.end;
      if (cable.to.kind !== source || cable.from.kind !== 'input') return [];
      if (end?.flow !== 'source' || end.source.kind !== 'input') return [];
      return [{ cable, port: end.source.span, taken: cable.from.span }];
    });
  }

  /** The half of the columns shown on a narrow screen. */
  show(half: Half) {
    this.drop();
    this.chosen.set(half);
  }

  open(drawer: Drawer) {
    this.drawer.set(drawer);
  }

  close() {
    this.drawer.set(null);
  }

  /** What a press on `id` takes in hand: where one cable arrives, that one; else a new one. */
  private take(id: string): Held | null {
    const port = this.ports().get(id)?.port;
    if (!port) return null;
    const arriving = this.view().cables.filter((c) => c.to === id);
    const picked = arriving.length === 1 ? arriving[0] : null;
    const from = picked ? this.ports().get(picked.from)?.port : port;
    if (!from || (!picked && from.targets.length === 0)) return null;
    const targets = new Set(from.targets.filter((target) => target !== id));
    return { from, home: id, picked, targets, pointer: null, over: null };
  }

  private at(event: PointerEvent): Point {
    const box = (event.currentTarget as HTMLElement).getBoundingClientRect();
    return { x: event.clientX - box.left, y: event.clientY - box.top };
  }

  /** The pointer pressed on the canvas: on a port, it takes a cable, or plugs in the one in hand;
   * on the head of a card, it moves it. */
  down(event: PointerEvent) {
    if (event.button !== 0) return;
    const start = this.at(event);
    const port = idAt(event.target, 'port');
    const held = this.held();
    if (held) {
      this.held.set(null);
      if (port !== null && held.targets.has(port)) void this.plug(held, port);
      return;
    }
    const head = idAt(event.target, 'head');
    const node = this.nodes().find((n) => n.id === head);
    if (port !== null) {
      if (this.busy()) return;
      const taken = this.take(port);
      if (!taken) return;
      this.held.set(taken);
      this.gesture = { kind: 'cable', start, moved: false };
      event.preventDefault();
    } else if (node && this.half() === null && !(event.target as Element).closest('button')) {
      this.gesture = { kind: 'node', node, at: this.places()[node.id], start, moved: false };
    } else {
      // on a cable, or on what cuts it, which a press must find there still as it ends
      if (idAt(event.target, 'cable') === null) this.pointed.set(null);
      return;
    }
    (event.currentTarget as HTMLElement).setPointerCapture(event.pointerId);
  }

  move(event: PointerEvent) {
    const pointer = this.at(event);
    const { gesture } = this;
    if (gesture && !gesture.moved) {
      const gone = Math.hypot(pointer.x - gesture.start.x, pointer.y - gesture.start.y);
      gesture.moved = gone >= SLOP;
    }
    const held = this.held();
    if (held) {
      const under = document.elementFromPoint(event.clientX, event.clientY);
      const port = idAt(under, 'port');
      const over = port !== null && (held.targets.has(port) || port === held.home) ? port : null;
      this.held.set({ ...held, pointer, over });
    } else if (gesture?.kind === 'node' && gesture.moved) {
      const { node, at, start } = gesture;
      const x = Math.max(0, Math.round(at.x + pointer.x - start.x));
      const y = Math.max(0, Math.round(at.y + pointer.y - start.y));
      this.moving.set(node.id);
      this.put.update((put) => ({ ...put, [node.id]: { x, y } }));
    } else if (event.pointerType !== 'touch') {
      this.point(event.target);
    }
  }

  /** The pointer let go. A press that did not move leaves its cable in hand, for the port pressed
   * next. */
  up() {
    const { gesture } = this;
    const held = this.held();
    this.gesture = null;
    if (gesture?.kind === 'node' && gesture.moved) {
      this.moving.set(null);
      void this.settle(gesture.node, gesture.at);
    } else if (gesture?.kind === 'cable' && gesture.moved && held) {
      this.held.set(null);
      if (held.over === null) {
        if (held.picked) void this.cut(held.picked.id);
      } else if (held.over !== held.home) void this.plug(held, held.over);
    }
  }

  /** The pointer taken away by the system: all is as it was. */
  lose() {
    const { gesture } = this;
    this.gesture = null;
    this.held.set(null);
    this.moving.set(null);
    if (gesture?.kind === 'node')
      this.put.update((put) => ({ ...put, [gesture.node.id]: gesture.at }));
  }

  /** The pointer left the canvas; a finger lifted is no pointer gone. */
  leave(event: PointerEvent) {
    if (event.pointerType !== 'touch') this.point(null);
  }

  /** What the pointer is over: the cables that have to do with it are told from the others. */
  private point(target: EventTarget | null) {
    const cable = idAt(target, 'cable');
    const port = idAt(target, 'port') ?? idAt(target, 'row');
    this.pointed.set(cable !== null ? { cable } : port !== null ? { port } : null);
  }

  /** A press on a cable, which shows what cuts it. */
  pick(cable: string) {
    this.pointed.set({ cable });
  }

  /** Enter on a port: its cable is in hand, then plugged into the port chosen next. */
  press(id: string) {
    if (this.busy()) return;
    const held = this.held();
    if (!held) this.held.set(this.take(id));
    else {
      this.held.set(null);
      if (held.targets.has(id)) void this.plug(held, id);
    }
  }

  /** Delete on a port: the cable alone on it, or the one in hand, is cut. */
  erase(id: string) {
    if (this.busy()) return;
    const picked = this.held()?.picked;
    const own = picked ? [picked] : this.view().cables.filter((c) => c.from === id || c.to === id);
    this.held.set(null);
    if (own.length === 1) void this.cut(own[0].id);
  }

  /** Escape: the cable in hand goes back where it was. Whether there was one. */
  drop(): boolean {
    const held = this.held() !== null;
    this.held.set(null);
    return held;
  }

  private async plug({ from, picked }: Held, target: string) {
    const index = portIndex(this.rig.schematic());
    const [a, b] = [index.get(from.id)?.port, index.get(target)?.port];
    const cable = a && b && joining(a, b);
    if (!cable) return;
    if (picked) await this.rig.rewire(cable, picked.cable);
    else await this.rig.connect(cable.from, cable.to);
  }

  /** The cable `id` cut, with a word that gives it back. */
  async cut(id: string) {
    const cut = this.view().cables.find((c) => c.id === id);
    if (!cut || !(await this.rig.disconnect(cut.cable))) return;
    const { from, to } = cut.cable;
    this.notices.show({
      text: t('Cable cut: {name}', { name: cut.name }),
      actions: [{ label: t('Undo'), run: () => void this.rig.connect(from, to) }],
    });
  }

  /** `node` kept where it was let go: back at `before` if the backend refuses. */
  private async settle(node: NodeView, before: Point) {
    if (await this.rig.place(node.id, this.places()[node.id])) return;
    this.put.update((put) => ({ ...put, [node.id]: before }));
  }

  /** Every card back in its column. */
  async tidy() {
    if (await this.rig.tidy()) this.put.set({});
  }

  /** The usual cables of the controller `device` laid, those it has not yet. */
  cable(device: DeviceKey): Promise<boolean> {
    return this.rig.cable(device);
  }

  /** A card the DJ added, off the page: a device is forgotten, the simulated record goes with its
   * cables, and a word that gives them back. */
  async remove({ device, title, sources }: NodeView) {
    if (device) return this.forget(device, title);
    const own = new Set(sources.map((port) => port.id));
    const cables = this.view().cables.filter((c) => own.has(c.from));
    if (!(await this.rig.simulate(false))) return;
    const back = async () => {
      if (!(await this.rig.simulate(true))) return;
      for (const { cable } of cables) await this.rig.connect(cable.from, cable.to);
    };
    this.notices.show({
      text: t('Removed: {name}', { name: title }),
      actions: [{ label: t('Undo'), run: () => void back() }],
    });
  }

  /** `device` forgotten once the DJ is sure: its cables and its settings go with it. */
  async forget(device: DeviceKey, name: string) {
    const sure = await this.confirm.ask({
      title: t('Forget {name}?', { name }),
      detail: t('Its cables and its settings are removed.'),
      confirm: t('Forget'),
      cancel: t('Cancel'),
    });
    if (!sure) return;
    this.close();
    await this.rig.forget(device);
  }
}

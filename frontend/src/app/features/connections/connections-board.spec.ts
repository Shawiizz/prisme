import { TestBed } from '@angular/core/testing';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import type { Schematic } from '../../core/models/backend';
import type { ControlState } from '../../core/models/engine';
import { EngineService } from '../../core/services/engine.service';
import { RigService } from '../../core/services/rig.service';
import { ConfirmService } from '../../shared/confirm/confirm';
import { NoticeService } from '../../shared/notice/notice';
import { ConnectionsBoard } from './connections-board';
import { PortView } from './connections-model';
import { HEADPHONES, MASTER, flx4, output, vinyl } from './connections-fixtures';

type Call = [command: string, args: Record<string, unknown>];

const VIEWPORT = { width: 1278, height: 665 };
const FLX4_IN = 'device:DDJ-FLX4:inputs';
const FLX4_OUT = 'device:DDJ-FLX4:outputs';

/** What the promises of the backend's answers have done once the page's tasks have run. */
const settled = () => new Promise((done) => setTimeout(done));

describe('ConnectionsBoard', () => {
  let calls: Call[];
  let board: ConnectionsBoard;

  /** The board on `schematic`, the backend mocked: the commands asked are `calls`. */
  function open(found: Schematic = flx4(), answer: (command: string) => unknown = () => null) {
    calls = [];
    mockIPC((command, args) => {
      calls.push([command, (args ?? {}) as Record<string, unknown>]);
      return answer(command);
    });
    TestBed.inject(EngineService).controls.set({ rig: found } as unknown as ControlState);
    board = TestBed.inject(ConnectionsBoard);
    board.viewport.set(VIEWPORT);
  }

  const port = (id: string): PortView =>
    board
      .nodes()
      .flatMap((n) => [...n.left, ...n.right])
      .find((p) => p.id === id)!;

  beforeEach(() => TestBed.configureTestingModule({ providers: [ConnectionsBoard] }));
  afterEach(() => clearMocks());

  describe('what it lays out', () => {
    it('puts each node where its column goes, and sizes the canvas to the window', () => {
      open();
      expect(board.places()).toEqual({
        [FLX4_IN]: { x: 40, y: 150 },
        prisme: { x: 419, y: 150 },
        [FLX4_OUT]: { x: 938, y: 150 },
      });
      expect(board.world()).toEqual(VIEWPORT);
    });

    it('lays out nothing before the room it has is known', () => {
      open();
      board.viewport.set(null);
      expect(board.places()).toEqual({});
      expect(board.world()).toBeNull();
    });

    it('draws each cable from the dot of its source to the dot of its sink', () => {
      open();
      const master = board.cables().find((c) => c.kind === 'master')!;
      expect(master.d).toBe('M859 226 C898.5 226 898.5 218 938 218');
      expect(master.middle).toEqual({ x: 898.5, y: 222 });
      expect(board.cables().map((c) => c.kind)).toEqual([
        'master',
        'headphones',
        'deck',
        'deck',
        'control',
      ]);
      expect(board.point('prisme|master')).toEqual({ x: 859, y: 226 });
      expect(board.point('nowhere')).toBeNull();
    });

    it('puts the node a position says where it says, over the place its column gives', () => {
      const found = flx4();
      open({
        ...found,
        nodes: found.nodes.map((n) =>
          n.id === 'prisme' ? { ...n, position: { x: 12, y: 34 } } : n,
        ),
      });
      expect(board.places()['prisme']).toEqual({ x: 12, y: 34 });
    });

    it('asks who mixes only where the DJ may have a mixer of their own', () => {
      open();
      expect(board.mixers()).toBeNull();
      open(vinyl());
      expect(board.mixers()).toEqual({ software: 'Prisme', external: 'Hardware mixer' });
    });

    it('shows the drawer of a device that is on the schematic, of a deck there is', () => {
      open(vinyl());
      board.open({ kind: 'device', device: 'UMC' });
      expect(board.shown()).toEqual({ kind: 'device', device: 'UMC' });
      board.open({ kind: 'device', device: 'gone' });
      expect(board.shown()).toBeNull();
      board.open({ kind: 'deck', deck: 1 });
      expect(board.shown()).toEqual({ kind: 'deck', deck: 1 });
      board.open({ kind: 'deck', deck: 2 });
      expect(board.shown()).toBeNull();
      board.open({ kind: 'mixer' });
      board.close();
      expect(board.shown()).toBeNull();
    });
  });

  describe('a cable held from the keyboard', () => {
    it('is picked up by Enter where it arrives, and put on the port Enter is pressed on next', async () => {
      open();
      board.activate(port(`${FLX4_OUT}|pair0`));
      expect(board.armed()).toBe(`${FLX4_OUT}|pair0`);
      expect(board.lifted()).toBe(`${FLX4_OUT}|pair0`);
      expect(board.holding()).toBe(true);
      expect(board.targets()).toEqual(
        new Set([`${FLX4_OUT}|pair0`, `${FLX4_OUT}|pair1`, 'prisme|master', 'prisme|headphones']),
      );
      expect(board.cables().map((c) => c.kind)).not.toContain('master');

      board.activate(port(`${FLX4_OUT}|pair1`));
      await settled();
      expect(board.holding()).toBe(false);
      expect(calls).toEqual([
        ['rig_connect', { from: MASTER, to: output('DDJ-FLX4', 1) }],
        ['rig_disconnect', { from: MASTER, to: output('DDJ-FLX4', 0) }],
      ]);
    });

    it('is a new one from where something plays, beside the one plugged there', async () => {
      open();
      board.activate(port('prisme|master'));
      expect(board.lifted()).toBeNull();
      expect(board.cables().map((c) => c.kind)).toContain('master');
      board.activate(port(`${FLX4_OUT}|pair1`));
      await settled();
      expect(calls).toEqual([['rig_connect', { from: MASTER, to: output('DDJ-FLX4', 1) }]]);
    });

    it('is put down where it was by Enter on the port it was picked up from, or by Escape', () => {
      open();
      board.activate(port('prisme|master'));
      board.activate(port('prisme|master'));
      expect(board.holding()).toBe(false);
      board.activate(port('prisme|headphones'));
      expect(board.cancel()).toBe(true);
      expect(board.holding()).toBe(false);
      expect(board.cancel()).toBe(false);
      expect(calls).toEqual([]);
    });

    it('does nothing for a port it cannot go to', () => {
      open(vinyl());
      board.activate(port('prisme|headphones'));
      board.activate(port('prisme|deck0'));
      expect(board.holding()).toBe(true);
      expect(calls).toEqual([]);
    });

    it('is none on the mixer nor on a controller, which Prisme joins by itself', () => {
      open();
      board.activate(port('prisme|mixer'));
      board.activate(port(`${FLX4_IN}|left`));
      expect(board.holding()).toBe(false);
    });

    it('is cut by Delete, with a word that gives it back', async () => {
      open();
      board.activate(port(`${FLX4_OUT}|pair1`));
      board.cut(port(`${FLX4_OUT}|pair1`));
      await settled();
      expect(calls).toEqual([['rig_disconnect', { from: HEADPHONES, to: output('DDJ-FLX4', 1) }]]);
      const notice = TestBed.inject(NoticeService).shown()!;
      expect(notice.text).toBe('Cable Headphones cut');
      notice.actions![0].run();
      await settled();
      expect(calls.at(-1)).toEqual([
        'rig_connect',
        { from: HEADPHONES, to: output('DDJ-FLX4', 1) },
      ]);
    });

    it('is cut by Delete on the port it is alone on, none if there are several', async () => {
      open();
      board.cut(port('prisme|master'));
      await settled();
      expect(calls.map(([command]) => command)).toEqual(['rig_disconnect']);
      const found = flx4();
      open({
        ...found,
        cables: [
          ...found.cables,
          {
            ...found.cables[0],
            id: 'second',
            to: `${FLX4_OUT}|pair1`,
            cable: { ...found.cables[0].cable!, to: output('DDJ-FLX4', 1) },
          },
        ],
      });
      board.cut(port('prisme|master'));
      await settled();
      expect(calls).toEqual([]);
    });
  });

  describe('while a change is applied', () => {
    it('lets go of what is pressed', async () => {
      let applied!: () => void;
      open(flx4(), (command) =>
        command === 'rig_reset' ? new Promise((done) => (applied = () => done(null))) : null,
      );
      const resetting = TestBed.inject(RigService).reset();
      expect(board.busy()).toBe(true);
      board.activate(port('prisme|master'));
      board.cut(port('prisme|headphones'));
      expect(board.holding()).toBe(false);
      applied();
      await resetting;
      board.activate(port('prisme|master'));
      expect(board.holding()).toBe(true);
    });
  });

  describe('the device the DJ is asked about', () => {
    const asking = (): Schematic => ({
      ...flx4(),
      offers: [
        { key: 'umc', name: 'UMC404HD', part: 'inputs' },
        { key: 'hdmi', name: 'HDMI', part: 'sound' },
      ],
    });

    it('is the first one, brought in or left as the DJ answers', async () => {
      open(asking());
      expect(board.offer()?.key).toBe('umc');
      expect(board.status()).toEqual({ ok: false, text: 'Plug UMC404HD into the decks?' });
      board.answer(true);
      board.answer(false);
      await settled();
      expect(calls).toEqual([['rig_adopt', { device: 'umc' }]]);
    });

    it('is declined once the first answer is applied', async () => {
      open(asking());
      board.answer(false);
      await settled();
      board.answer(false);
      await settled();
      expect(calls).toEqual([
        ['rig_decline', { device: 'umc' }],
        ['rig_decline', { device: 'umc' }],
      ]);
    });

    it('is nothing to answer when nothing is asked', async () => {
      open();
      expect(board.offer()).toBeNull();
      board.answer(true);
      await settled();
      expect(calls).toEqual([]);
    });
  });

  describe('what the DJ is sure of', () => {
    it('cables everything again once they say yes, and leaves it as it is if they say no', async () => {
      open();
      const confirm = TestBed.inject(ConfirmService);
      const no = board.tidy();
      expect(confirm.asking()?.title).toBe('Cable everything again?');
      confirm.answer(false);
      await no;
      expect(calls).toEqual([]);
      const yes = board.tidy();
      confirm.answer(true);
      await yes;
      expect(calls).toEqual([['rig_reset', {}]]);
    });

    it('forgets a device once they say yes, its drawer closed', async () => {
      open(vinyl(true));
      board.open({ kind: 'device', device: 'UMC' });
      const confirm = TestBed.inject(ConfirmService);
      const forgetting = board.forget('UMC', 'UMC404HD');
      expect(confirm.asking()?.title).toBe('Forget UMC404HD?');
      confirm.answer(true);
      await forgetting;
      expect(calls).toEqual([['rig_forget', { device: 'UMC' }]]);
      expect(board.drawer()).toBeNull();
    });
  });

  describe('a press of the pointer', () => {
    let world: HTMLElement;
    let dot: HTMLElement;
    let over: Element | null;

    /** A pointer event as the page gets it, from `target`. */
    const event = (type: string, target: HTMLElement, x: number, y: number) => {
      const e = new MouseEvent(type, { clientX: x, clientY: y, bubbles: true, button: 0 });
      Object.defineProperty(e, 'pointerId', { value: 1 });
      Object.defineProperty(e, 'pointerType', { value: 'mouse' });
      Object.defineProperty(e, 'currentTarget', { value: target });
      return e as unknown as PointerEvent;
    };
    const fire = (type: string, x: number, y: number) =>
      dot.dispatchEvent(new MouseEvent(type, { clientX: x, clientY: y }));

    beforeEach(() => {
      world = document.createElement('div');
      world.className = 'world';
      world.innerHTML = `
        <div data-port="${FLX4_OUT}|pair1" id="pair1"></div>
        <div data-port="prisme|mixer" id="control"></div>
        <div id="nothing"></div>
        <button id="dot"></button>`;
      document.body.append(world);
      dot = world.querySelector<HTMLElement>('#dot')!;
      Object.assign(dot, { setPointerCapture: vi.fn() });
      over = null;
      document.elementFromPoint = () => over;
    });
    afterEach(() => {
      Reflect.deleteProperty(document, 'elementFromPoint');
      world.remove();
    });

    it('holds a cable only once the pointer has gone a few pixels, so a click does nothing', async () => {
      open();
      board.press(port('prisme|master'), event('pointerdown', dot, 859, 226));
      fire('pointermove', 861, 227);
      expect(board.holding()).toBe(false);
      fire('pointerup', 861, 227);
      await settled();
      expect(board.holding()).toBe(false);
      expect(calls).toEqual([]);
    });

    it('pulls another cable from where something plays to the port it is let go over', async () => {
      open();
      board.press(port('prisme|master'), event('pointerdown', dot, 859, 226));
      over = world.querySelector('#pair1');
      fire('pointermove', 940, 270);
      expect(board.holding()).toBe(true);
      expect(board.hover()).toBe(`${FLX4_OUT}|pair1`);
      expect(board.lifted()).toBeNull();
      expect(board.heldCable()?.kind).toBe('master');
      expect(board.heldCable()?.d).toMatch(/^M859 226 C/);
      fire('pointerup', 940, 270);
      await settled();
      expect(board.holding()).toBe(false);
      expect(calls).toEqual([['rig_connect', { from: MASTER, to: output('DDJ-FLX4', 1) }]]);
    });

    it('moves the end of a cable to the port it is let go over', async () => {
      open();
      board.press(port(`${FLX4_OUT}|pair0`), event('pointerdown', dot, 938, 218));
      over = world.querySelector('#pair1');
      fire('pointermove', 940, 270);
      expect(board.lifted()).toBe(`${FLX4_OUT}|pair0`);
      // held from the end that stays to the port it is over
      expect(board.heldCable()?.d).toMatch(/^M859 226 C/);
      fire('pointerup', 940, 270);
      await settled();
      expect(calls.map(([command]) => command)).toEqual(['rig_connect', 'rig_disconnect']);
      expect(calls[0][1]).toEqual({ from: MASTER, to: output('DDJ-FLX4', 1) });
    });

    it('cuts a cable that is let go over nothing, with a word that gives it back', async () => {
      open();
      board.press(port(`${FLX4_OUT}|pair1`), event('pointerdown', dot, 938, 264));
      over = world.querySelector('#nothing');
      fire('pointermove', 600, 500);
      expect(board.hover()).toBeNull();
      fire('pointerup', 600, 500);
      await settled();
      expect(calls).toEqual([['rig_disconnect', { from: HEADPHONES, to: output('DDJ-FLX4', 1) }]]);
      expect(TestBed.inject(NoticeService).shown()?.text).toBe('Cable Headphones cut');
    });

    it('does not hold the cable over a port it cannot go to, and lets go if the press is lost', async () => {
      open();
      board.press(port('prisme|master'), event('pointerdown', dot, 859, 226));
      over = world.querySelector('#control');
      fire('pointermove', 900, 450);
      expect(board.hover()).toBeNull();
      fire('pointercancel', 900, 450);
      await settled();
      expect(board.holding()).toBe(false);
      expect(calls).toEqual([]);
    });
  });

  describe('a node dragged by its head', () => {
    let head: HTMLElement;
    const fire = (type: string, x: number, y: number) =>
      head.dispatchEvent(new MouseEvent(type, { clientX: x, clientY: y }));
    const press = (ended?: (moved: boolean) => void) => {
      const e = new MouseEvent('pointerdown', { clientX: 500, clientY: 160, button: 0 });
      Object.defineProperty(e, 'pointerId', { value: 1 });
      Object.defineProperty(e, 'pointerType', { value: 'mouse' });
      Object.defineProperty(e, 'currentTarget', { value: head });
      board.dragNode(
        board.nodes().find((n) => n.id === 'prisme')!,
        e as unknown as PointerEvent,
        ended,
      );
    };

    beforeEach(() => {
      head = document.createElement('header');
      Object.assign(head, { setPointerCapture: vi.fn() });
    });

    it('follows the pointer once it has gone a few pixels, and stays where it is let go', async () => {
      open();
      const ended = vi.fn();
      press(ended);
      fire('pointermove', 502, 161);
      expect(board.dragging()).toBeNull();
      fire('pointermove', 560, 190);
      expect(board.dragging()).toBe('prisme');
      expect(board.places()['prisme']).toEqual({ x: 479, y: 180 });
      // its cables go with it
      expect(board.point('prisme|master')).toEqual({ x: 919, y: 256 });
      fire('pointerup', 560, 190);
      await settled();
      expect(board.dragging()).toBeNull();
      expect(ended).toHaveBeenCalledWith(true);
      expect(calls).toEqual([['rig_move', { node: 'prisme', x: 479, y: 180 }]]);
      // held where it was put until the schematic tells it moved
      expect(board.places()['prisme']).toEqual({ x: 479, y: 180 });
    });

    it('is where the schematic puts it once the schematic says it moved', async () => {
      open();
      press();
      fire('pointermove', 560, 190);
      fire('pointerup', 560, 190);
      await settled();
      const told = flx4();
      TestBed.inject(EngineService).controls.set({
        rig: {
          ...told,
          nodes: told.nodes.map((n) =>
            n.id === 'prisme' ? { ...n, position: { x: 600, y: 200 } } : n,
          ),
        },
      } as unknown as ControlState);
      expect(board.places()['prisme']).toEqual({ x: 600, y: 200 });
    });

    it('is not dragged by a press on a key of its head, which is pressed', async () => {
      open();
      const key = document.createElement('button');
      head.append(key);
      const e = new MouseEvent('pointerdown', { clientX: 500, clientY: 160, button: 0 });
      Object.defineProperty(e, 'pointerId', { value: 1 });
      Object.defineProperty(e, 'target', { value: key });
      Object.defineProperty(e, 'currentTarget', { value: head });
      const ended = vi.fn();
      board.dragNode(
        board.nodes().find((n) => n.id === 'prisme')!,
        e as unknown as PointerEvent,
        ended,
      );
      fire('pointermove', 560, 190);
      fire('pointerup', 560, 190);
      await settled();
      expect(ended).not.toHaveBeenCalled();
      expect(calls).toEqual([]);
    });

    it('is a click, not a drag, below a few pixels', async () => {
      open();
      const ended = vi.fn();
      press(ended);
      fire('pointermove', 501, 161);
      fire('pointerup', 501, 161);
      await settled();
      expect(ended).toHaveBeenCalledWith(false);
      expect(calls).toEqual([]);
      expect(board.places()['prisme']).toEqual({ x: 419, y: 150 });
    });

    it('goes back where it was if the move is lost', async () => {
      open(flx4(), (command) => {
        if (command === 'rig_move') throw { code: 'other', message: 'no' };
        return null;
      });
      press();
      fire('pointermove', 560, 190);
      fire('pointerup', 560, 190);
      await settled();
      expect(board.places()['prisme']).toEqual({ x: 419, y: 150 });
    });
  });
});

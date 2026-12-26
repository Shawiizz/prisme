import { ComponentFixture, TestBed } from '@angular/core/testing';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import type {
  DeckSettings,
  DeviceSettings,
  DriverChoice,
  EngineStatus,
  Schematic,
} from '../../core/models/backend';
import type { ControlState } from '../../core/models/engine';
import { EngineService } from '../../core/services/engine.service';
import { NavigationService } from '../../core/services/navigation.service';
import { RigService } from '../../core/services/rig.service';
import { ConfirmService } from '../../shared/confirm/confirm';
import { NoticeService } from '../../shared/notice/notice';
import { Connections } from './connections';
import {
  CABLED,
  FLX4,
  PLUGGED,
  control,
  input,
  node,
  output,
  schematic,
  side,
  sink,
  source,
} from './patch-fixtures';

type Call = [command: string, args: Record<string, unknown>];

const CARD: DeviceSettings = {
  key: 'flx4',
  name: 'Pioneer DDJ-FLX4',
  present: true,
  controller: FLX4,
  drivers: [{ backend: 'wasapi', outputs: 4, inputs: 2 }],
  driver: 'wasapi',
  bufferSizes: [128, 256, 512].map((frames) => ({ frames, ms: (frames * 1000) / 48000 })),
  bufferFrames: null,
  sampleRate: 48000,
  outputs: 4,
  inputs: 2,
};

const DECKS = [0, 1].map(() => ({
  vinylEnabled: false,
  layeredOn: null,
  timecode: 'serato_cv02_a',
  rpm: '33',
  leadInS: null,
  recordLeadInS: 4,
  swapChannels: false,
})) as unknown as DeckSettings[];

describe('Connections', () => {
  let fixture: ComponentFixture<Connections>;
  let calls: Call[];
  let under: Element | null;

  beforeEach(() => {
    under = null;
    document.elementFromPoint = () => under;
    HTMLElement.prototype.setPointerCapture = () => {};
  });
  afterEach(() => {
    fixture.destroy();
    clearMocks();
    vi.unstubAllGlobals();
    Reflect.deleteProperty(document, 'elementFromPoint');
    Reflect.deleteProperty(HTMLElement.prototype, 'setPointerCapture');
  });

  /** The page open on `found`, in a window as large as a laptop's. */
  async function open(found: Schematic, answer: (command: string) => unknown = () => null) {
    calls = [];
    // the canvas is measured as soon as it is watched, which the test runner cannot do
    vi.stubGlobal(
      'ResizeObserver',
      class {
        constructor(private readonly measured: ResizeObserverCallback) {}
        observe(target: Element) {
          const contentRect = { width: 1278, height: 665 } as DOMRectReadOnly;
          this.measured([{ target, contentRect } as ResizeObserverEntry], this as never);
        }
        unobserve() {}
        disconnect() {}
      },
    );
    mockIPC((command, args) => {
      calls.push([command, (args ?? {}) as Record<string, unknown>]);
      return answer(command) ?? (command === 'rig_device' ? CARD : null);
    });
    TestBed.inject(EngineService).controls.set({
      rig: found,
      routing: { internal: true, channels: true },
      mixer: {
        knobs: { crossfader: { at: 0.5, home: 0.5 } },
        eqCut: 'whole',
        crossfaderCurve: 'smooth',
        limiter: true,
        talkoverDepthDb: -12,
      },
      preferences: {
        dj: { recordFormat: 'flac', playOnPastEnd: false },
        choices: { talkoverDepths: [-6, -9, -12, -18] },
      },
      audio: { info: null, asked: null, busy: null },
    } as unknown as ControlState);
    TestBed.inject(EngineService).decks.set(DECKS);
    fixture = TestBed.createComponent(Connections);
    fixture.detectChanges();
    fixture.detectChanges();
    await fixture.whenStable();
  }

  const element = () => fixture.nativeElement as HTMLElement;
  /** The page drawn again once the backend's answers came. */
  const tick = async () => {
    fixture.detectChanges();
    await new Promise((done) => setTimeout(done));
    fixture.detectChanges();
  };
  const texts = (selector: string) =>
    [...element().querySelectorAll(selector)].map((e) =>
      e.textContent!.replace(/\s+/g, ' ').trim(),
    );
  const button = (name: string) =>
    [...element().querySelectorAll<HTMLButtonElement>('button')].find((b) =>
      b.textContent!.includes(name),
    )!;
  const dot = (port: string) => element().querySelector<HTMLElement>(`[data-port="${port}"]`)!;
  const row = (port: string) => element().querySelector<HTMLElement>(`[data-row="${port}"]`)!;

  /** The pointer on `target`, `at` px from where the canvas begins. */
  function pointer(type: string, target: Element, at: [number, number] = [0, 0]) {
    under = target;
    const [clientX, clientY] = at;
    target.dispatchEvent(new MouseEvent(type, { clientX, clientY, bubbles: true, button: 0 }));
    fixture.detectChanges();
  }
  const world = () => element().querySelector('.world')!;
  async function drag(from: Element, to: Element) {
    pointer('pointerdown', from);
    pointer('pointermove', to, [40, 40]);
    pointer('pointerup', to, [40, 40]);
    await tick();
  }
  async function click(target: Element) {
    pointer('pointerdown', target);
    pointer('pointerup', target);
    await tick();
  }
  const key = async (target: Element, name: string) => {
    target.dispatchEvent(new KeyboardEvent('keydown', { key: name, bubbles: true }));
    await tick();
  };
  const laid = (from: unknown, to: unknown) => ['rig_connect', { from, to }];
  const cut = (from: unknown, to: unknown) => ['rig_disconnect', { from, to }];
  const headphones = { kind: 'headphones' };

  it('shows every device there is, with nothing cabled that the DJ did not', async () => {
    await open(schematic(PLUGGED));
    expect(texts('app-patch-node b')).toEqual([
      'Pioneer DDJ-FLX4',
      'Prisme',
      'Pioneer DDJ-FLX4',
      'Computer',
    ]);
    expect(element().querySelectorAll('[data-cable]')).toHaveLength(0);
    expect(texts('.status')).toEqual(['No output is cabled']);
  });

  it('draws a cable from the port pressed to the one it is let go on', async () => {
    await open(schematic(PLUGGED));
    await drag(dot('headphones'), dot('cable'));
    expect(calls).toEqual([laid(headphones, output('cable'))]);
    await drag(dot('deckB'), dot('left'));
    expect(calls[1]).toEqual(laid(control({ kind: 'deck', deck: 0 }), { kind: 'deck', deck: 1 }));
  });

  it('shows where the cable in hand can go, and lets it go nowhere else', async () => {
    await open(schematic(PLUGGED));
    pointer('pointerdown', dot('master'));
    pointer('pointermove', dot('deckA'), [40, 40]);
    expect(row('speakers').classList).toContain('is-target');
    expect(row('deckA').classList).toContain('is-out');
    expect(element().querySelector('.in-hand path')).not.toBeNull();
    pointer('pointerup', dot('deckA'), [40, 40]);
    await tick();
    expect(calls).toEqual([]);
    expect(element().querySelector('.in-hand')).toBeNull();
  });

  it('joins two ports pressed one after the other, and lets go on a press elsewhere', async () => {
    await open(schematic(PLUGGED));
    await click(dot('master'));
    expect(row('master').classList).toContain('is-anchor');
    await click(dot('speakers'));
    expect(calls).toEqual([laid({ kind: 'master' }, output('flx4'))]);
    await click(dot('master'));
    await click(world());
    await click(dot('speakers'));
    expect(row('speakers').classList).toContain('is-anchor');
    expect(calls).toHaveLength(1);
  });

  it('draws another cable where one leaves, and picks up the one that arrives', async () => {
    await open(schematic(PLUGGED, CABLED));
    await drag(dot('headphones'), dot('realtek'));
    expect(calls).toEqual([laid(headphones, output('realtek'))]);
    calls = [];
    await drag(dot('cable'), dot('realtek'));
    expect(calls).toEqual([laid(headphones, output('realtek')), cut(headphones, output('cable'))]);
  });

  it('leaves a cable put back where it was, and cuts one let go on nothing', async () => {
    await open(schematic(PLUGGED, CABLED));
    await drag(dot('cable'), dot('cable'));
    expect(calls).toEqual([]);
    await drag(dot('cable'), world());
    expect(calls).toEqual([cut(headphones, output('cable'))]);
    const notice = TestBed.inject(NoticeService).shown()!;
    expect(notice.text).toBe('Cable cut: Headphones to CABLE Input');
    notice.actions![0].run();
    await tick();
    expect(calls[1]).toEqual(laid(headphones, output('cable')));
  });

  it('is as it was once the press is lost', async () => {
    await open(schematic(PLUGGED, CABLED));
    pointer('pointerdown', dot('cable'));
    pointer('pointermove', world(), [40, 40]);
    pointer('pointercancel', world());
    await tick();
    expect(calls).toEqual([]);
    expect(element().querySelectorAll('[data-cable]')).toHaveLength(CABLED.length);
  });

  it('cuts the cable pointed at by the cross in its middle, the others stepping back', async () => {
    await open(schematic(PLUGGED, CABLED));
    expect(element().querySelector('.cut')).toBeNull();
    const cable = element().querySelector('[data-cable="master>speakers"]')!;
    pointer('pointermove', cable);
    expect(element().querySelectorAll('.is-dim')).toHaveLength(CABLED.length - 1);
    const drawn = [...element().querySelectorAll('[data-cable]')];
    expect(drawn.at(-1)!.getAttribute('data-cable')).toBe('master>speakers');
    const cross = () => element().querySelector('.cut')!;
    const pressed = cross();
    pointer('pointerdown', pressed);
    await tick();
    expect(cross()).toBe(pressed);
    pointer('pointerup', pressed);
    pressed.dispatchEvent(new MouseEvent('click', { bubbles: true }));
    await tick();
    expect(calls).toEqual([cut({ kind: 'master' }, output('flx4'))]);
  });

  it('keeps the cross of the cable touched once the finger is lifted, until another touch', async () => {
    await open(schematic(PLUGGED, CABLED));
    const cable = element().querySelector('[data-cable="master>speakers"]')!;
    const lift = () => {
      const gone = new MouseEvent('pointerleave');
      world().dispatchEvent(Object.assign(gone, { pointerType: 'touch' }));
      fixture.detectChanges();
    };
    pointer('pointerdown', cable);
    lift();
    cable.dispatchEvent(new MouseEvent('click', { bubbles: true }));
    fixture.detectChanges();
    lift();
    expect(element().querySelector('.cut')).not.toBeNull();
    pointer('pointerdown', world());
    expect(element().querySelector('.cut')).toBeNull();
  });

  it('is wired from the keyboard alone', async () => {
    await open(schematic(PLUGGED, CABLED));
    await key(dot('booth'), 'Enter');
    await key(dot('realtek'), 'Enter');
    expect(calls).toEqual([laid({ kind: 'booth' }, output('realtek'))]);
    await key(dot('booth'), 'Enter');
    await key(element(), 'Escape');
    await key(dot('phones'), 'Delete');
    expect(calls[1]).toEqual(cut(headphones, output('flx4', 1)));
    await key(dot('headphones'), 'Delete');
    expect(calls).toHaveLength(2);
  });

  it('moves a card by its head and remembers where, until it is tidied up', async () => {
    await open(schematic(PLUGGED));
    expect(button('Tidy up')).toBeUndefined();
    const head = element().querySelector('[data-head="flx4:outputs"]')!;
    await drag(head, head);
    const [[command, moved]] = calls as [string, { node: string; x: number; y: number }][];
    expect([command, moved.node]).toEqual(['rig_move', 'flx4:outputs']);
    const card = element().querySelectorAll<HTMLElement>('app-patch-node')[2];
    expect(card.style.transform).toBe(`translate(${moved.x}px, ${moved.y}px)`);
    button('Tidy up').click();
    await tick();
    expect(calls[1]).toEqual(['rig_tidy', {}]);
    expect(card.style.transform).toBe(`translate(${moved.x - 40}px, ${moved.y - 40}px)`);
  });

  it('keeps a device away with its cables, to forget once the DJ is sure', async () => {
    const away = PLUGGED.map((n) => (n.id === 'flx4:outputs' ? { ...n, present: false } : n));
    await open(schematic(away, CABLED));
    expect(element().querySelectorAll('g.is-broken')).toHaveLength(2);
    const ask = vi.spyOn(TestBed.inject(ConfirmService), 'ask').mockResolvedValue(true);
    button('Forget').click();
    await tick();
    expect(ask).toHaveBeenCalledOnce();
    expect(calls).toEqual([['rig_forget', { device: 'flx4' }]]);
  });

  it('lays the usual cables of a controller that has not all of them', async () => {
    await open(schematic(PLUGGED));
    expect(button('Recommended cables')).toBeUndefined();
    const lacking = PLUGGED.map((n) =>
      n.id === 'flx4:inputs' ? { ...n, device: { ...n.device!, cables: true } } : n,
    );
    await open(schematic(lacking));
    button('Recommended cables').click();
    await tick();
    expect(calls).toEqual([['rig_cable', { device: 'flx4' }]]);
  });

  it('opens the settings of a card, of what the computer has, of a deck, of the mixing', async () => {
    await open(schematic(PLUGGED, CABLED));
    const title = () => texts('app-connection-drawer h3')[0];
    element().querySelector<HTMLElement>('.head button')!.click();
    await tick();
    expect(title()).toBe('Pioneer DDJ-FLX4');
    button('CABLE Input').click();
    await tick();
    expect(title()).toBe('CABLE Input VB-Audio Virtual Cable');
    expect(calls).toContainEqual(['rig_device', { device: 'cable' }]);
    button('Deck B').click();
    await tick();
    expect(title()).toBe('Deck B');
    button('Mixing').click();
    await tick();
    expect(texts('app-mixer-drawer .name')).toContain('Crossfader curve');
    const cuts = 'app-mixer-drawer app-connection-choice:first-of-type';
    expect(texts(`${cuts} [aria-checked="true"]`)).toEqual(['Silence']);
    button('−26 dB').click();
    await tick();
    expect(calls.at(-1)).toEqual(['set_eq_cut', { cut: 'part' }]);
  });

  it('shows what is known of a card while its other drivers are looked for', async () => {
    let found!: (drivers: DriverChoice[]) => void;
    const drivers = new Promise<DriverChoice[]>((done) => (found = done));
    await open(schematic(PLUGGED), (command) =>
      command === 'rig_device_drivers' ? drivers : null,
    );
    element().querySelector<HTMLElement>('.head button')!.click();
    await tick();
    const offered = () =>
      texts('app-device-drawer app-connection-choice:first-of-type .pr-seg button');
    const ring = () => element().querySelector('app-device-drawer .pr-ring');
    expect(offered()).toEqual(['WASAPI']);
    expect(ring()).not.toBeNull();
    expect(texts('app-device-drawer .name')).toContain('Sample rate');
    found([...CARD.drivers, { backend: 'asio', outputs: 4, inputs: 2 }]);
    await tick();
    await tick();
    expect(offered()).toEqual(['WASAPI', 'ASIO']);
    expect(ring()).toBeNull();
  });

  it('takes one input of a pair for the microphone, or both', async () => {
    await open(schematic(PLUGGED, [['flx4mic', 'mic']]));
    row('mic').querySelector<HTMLElement>('.name button')!.click();
    await tick();
    expect(texts('app-live-drawer .pr-seg button')).toEqual(['1', '2', '1-2']);
    expect(texts('app-live-drawer [aria-checked="true"]')).toEqual(['1-2']);
    element().querySelector<HTMLElement>('app-live-drawer .pr-seg button')!.click();
    await tick();
    const one = { ...input('flx4'), span: { first: 0, stereo: false } };
    expect(calls).toContainEqual(laid(one, { kind: 'mic' }));
  });

  it('takes what is wanted of each microphone when there are several', async () => {
    const umc = side('umc', 'inputs', [source('umcin', input('umc'))]);
    await open(
      schematic(
        [...PLUGGED, umc],
        [
          ['flx4mic', 'mic'],
          ['umcin', 'mic'],
        ],
      ),
    );
    row('mic').querySelector<HTMLElement>('.name button')!.click();
    await tick();
    const choices = 'app-live-drawer app-connection-choice';
    expect(texts(`${choices} .name`)).toEqual(['Pioneer DDJ-FLX4', 'umc']);
    element().querySelector<HTMLElement>(`${choices}:last-of-type .pr-seg button`)!.click();
    await tick();
    const one = { ...input('umc'), span: { first: 0, stereo: false } };
    expect(calls).toContainEqual(laid(one, { kind: 'mic' }));
    expect(calls).toContainEqual(['rig_disconnect', { from: input('umc'), to: { kind: 'mic' } }]);
  });

  it('times the round trip of a card, on the channels it has', async () => {
    const umc = [
      side('umc', 'inputs', [source('in', input('umc'))]),
      side('umc', 'outputs', [sink('out', output('umc'))]),
    ];
    const answers: Record<string, unknown> = {
      rig_device: { ...CARD, key: 'umc', controller: null, outputs: 2 },
      measure_latency: { roundTripMs: 7.25, sampleRate: 48000 },
    };
    await open(schematic(umc), (command) => answers[command] ?? null);
    element().querySelector<HTMLElement>('.head button')!.click();
    await tick();
    expect(texts('app-device-drawer option')).toEqual(['Out 1', 'Out 2', 'In 1', 'In 2']);
    button('Measure').click();
    await tick();
    expect(calls).toContainEqual(['measure_latency', { device: 'umc', output: 1, input: 1 }]);
    expect(texts('app-device-drawer .pr-chip')).toContain('7.3 ms round trip');
  });

  it('starts the audio again once it has stopped or failed', async () => {
    await open(schematic(PLUGGED, CABLED));
    const { status } = TestBed.inject(EngineService);
    const running = (engineFailed: boolean) =>
      ({ audioRunning: true, health: { engineFailed }, decks: [] }) as unknown as EngineStatus;
    status.set(running(true));
    await tick();
    expect(texts('.status')).toEqual(['audio stopped']);
    button('Start the audio again').click();
    await tick();
    expect(calls).toContainEqual(['restart_audio', {}]);
    status.set(running(false));
    await tick();
    expect(texts('.status')).toEqual(['Ready']);
  });

  it('puts the simulated record on the page', async () => {
    await open(schematic(PLUGGED));
    button('Add').click();
    await tick();
    button('Simulated record').click();
    await tick();
    expect(calls).toEqual([['rig_simulate', { shown: true }]]);
  });

  it('takes off what was added there, the simulated record with a way back', async () => {
    const disc = node('simulated', [source('disc', { kind: 'simulated' })], {
      kind: 'simulated',
      icon: 'record',
      column: 'left',
      added: true,
    });
    const big = side('big', 'outputs', [sink('big', output('big'))], { added: true });
    const fed: [string, string][] = [['disc', 'deckA']];
    await open(schematic([...PLUGGED, disc, big], fed));
    const removes = [...element().querySelectorAll('.head button')]
      .map((b) => b.getAttribute('aria-label')!)
      .filter((label) => label.startsWith('Remove'));
    expect(removes).toEqual(['Remove Simulated record', 'Remove big']);
    element().querySelector<HTMLElement>('[aria-label="Remove Simulated record"]')!.click();
    await tick();
    expect(calls).toEqual([['rig_simulate', { shown: false }]]);
    const { actions } = TestBed.inject(NoticeService).shown()!;
    actions![0].run();
    await tick();
    expect(calls.slice(1)).toEqual([
      ['rig_simulate', { shown: true }],
      laid({ kind: 'simulated' }, { kind: 'deck', deck: 0 }),
    ]);
  });

  it('asks the drivers for what no card stands for, only once told to', async () => {
    const device = { key: 'asio:big', name: 'Big ASIO', backend: 'asio' };
    await open(schematic(), (command) => (command === 'rig_driver_devices' ? [device] : null));
    button('Add').click();
    await tick();
    expect(calls).toEqual([]);
    button('Other driver').click();
    await tick();
    expect(texts('.menu button')).toEqual(['Big ASIO ASIO']);
    button('Big ASIO').click();
    await tick();
    expect(calls).toContainEqual(['rig_add_driver', { device }]);
    expect(element().querySelector('.menu')).toBeNull();
  });

  it('takes nothing in hand while a change is applied', async () => {
    let applied!: () => void;
    await open(schematic(PLUGGED), (command) =>
      command === 'rig_simulate' ? new Promise((done) => (applied = () => done(null))) : null,
    );
    const simulating = TestBed.inject(RigService).simulate(true);
    fixture.detectChanges();
    expect(button('Add').disabled).toBe(true);
    expect(element().getAttribute('aria-busy')).toBe('true');
    await drag(dot('master'), dot('speakers'));
    expect(calls).toHaveLength(1);
    applied();
    await simulating;
    fixture.detectChanges();
    expect(button('Add').disabled).toBe(false);
  });

  it('closes with Escape, and with the key that goes back to the decks', async () => {
    await open(schematic());
    const navigation = TestBed.inject(NavigationService);
    navigation.openConnections();
    document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }));
    expect(navigation.connections()).toBe(false);
    navigation.openConnections();
    button('Decks').click();
    expect(navigation.connections()).toBe(false);
  });
});

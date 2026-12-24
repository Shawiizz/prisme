import { ComponentFixture, TestBed } from '@angular/core/testing';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import type {
  DeckSettings,
  DeviceSettings,
  EngineStatus,
  Schematic,
} from '../../core/models/backend';
import type { ControlState } from '../../core/models/engine';
import { EngineService } from '../../core/services/engine.service';
import { NavigationService } from '../../core/services/navigation.service';
import { RigService } from '../../core/services/rig.service';
import { Connections } from './connections';
import { flx4, input, vinyl, withMic } from './connections-fixtures';

type Call = [command: string, args: Record<string, unknown>];

const CARD: DeviceSettings = {
  key: 'DDJ-FLX4',
  name: 'DDJ-FLX4',
  present: true,
  controller: {
    port: 'DDJ-FLX4',
    model: 'DDJ-FLX4',
    mixesInSoftware: true,
    mixesHeadphones: true,
    sides: [],
    open: true,
  },
  drivers: [
    { backend: 'asio', outputs: 4, inputs: 0 },
    { backend: 'wasapi', outputs: 4, inputs: 0 },
  ],
  driver: null,
  inUse: 'asio',
  bufferSizes: [128, 256, 512].map((frames) => ({ frames, ms: (frames * 1000) / 48000 })),
  bufferFrames: null,
  sampleRate: 48000,
  outputs: 4,
  inputs: 0,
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
  afterEach(() => {
    fixture.destroy();
    clearMocks();
    vi.unstubAllGlobals();
  });

  /** The screen open on `found`, in a window as large as a laptop's. */
  async function open(
    found: Schematic = flx4(),
    answer: (command: string) => unknown = () => null,
  ) {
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
      mixer: {
        knobs: { crossfader: { at: 0.5, home: 0.5 } },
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
  const press = async (selector: string) => {
    element().querySelector<HTMLElement>(selector)!.click();
    await tick();
  };
  const texts = (selector: string) =>
    [...element().querySelectorAll(selector)].map((e) =>
      e.textContent!.replace(/\s+/g, ' ').trim(),
    );
  const button = (name: string) =>
    [...element().querySelectorAll<HTMLButtonElement>('button')].find((b) =>
      b.textContent!.includes(name),
    )!;

  it('draws the nodes of the schematic with their ports, each told to a reader of the screen', async () => {
    await open();
    expect(texts('app-prisme-node .head b, app-connection-node .head b')).toEqual([
      'DDJ-FLX4',
      'Prisme',
      'DDJ-FLX4',
    ]);
    expect(texts('app-connection-node .head small')).toEqual(['Controller', 'Sound card']);
    expect(texts('app-connection-node .pt')).toEqual([
      'Left side',
      'Right side',
      'Faders and knobs',
      'Speakers',
      'Headphones',
    ]);
    const labels = [...element().querySelectorAll('button.port')].map((b) =>
      b.getAttribute('aria-label'),
    );
    expect(labels).toEqual([
      'Prisme: Deck A, cabled',
      'Prisme: Deck B, cabled',
      'Prisme: Master, cabled',
      'Prisme: Headphones, cabled',
      'DDJ-FLX4: Speakers, cabled',
      'DDJ-FLX4: Headphones, cabled',
    ]);
    expect(element().querySelectorAll('svg.cables path.cable')).toHaveLength(5);
    expect(texts('.status')).toEqual(['Everything is cabled']);
    expect(texts('.key')).toEqual(['Master', 'Headphones', 'Decks']);
  });

  it('says what is wrong, a device that is away left as it was with a key to forget it', async () => {
    await open(vinyl(true));
    expect(texts('.status')).toEqual(['UMC is unplugged']);
    expect(element().querySelectorAll('app-connection-node.is-ghost')).toHaveLength(2);
    expect(texts('app-connection-node .foot button')).toEqual(['Forget', 'Forget']);
    expect(element().querySelectorAll('svg.cables path.is-broken')).toHaveLength(4);
  });

  it('draws a deck as one line, named once, from what comes into it to where it plays', async () => {
    await open(vinyl());
    expect(texts('app-prisme-node .deck')).toEqual(['A Deck A', 'B Deck B']);
    expect(texts('app-prisme-node .outs .pt')).toEqual(['Headphones']);
    expect(element().querySelector('app-prisme-node .mixer')).toBeNull();
    const lines = element().querySelectorAll('app-prisme-node app-connection-port.is-lane');
    expect([...lines].map((l) => l.getAttribute('data-port'))).toEqual([
      'prisme|input0',
      'prisme|input1',
      'prisme|deck0',
      'prisme|deck1',
    ]);
  });

  it('opens the settings of a deck from its name', async () => {
    await open(vinyl());
    await press('app-prisme-node .deck');
    expect(element().querySelector('app-connection-drawer h3')?.textContent).toContain('Deck A');
  });

  it('takes one input of a pair for the microphone, or both', async () => {
    await open(withMic(vinyl(), 3));
    button('Microphone').click();
    await tick();
    expect(texts('app-live-drawer .pr-seg button')).toEqual(['3', '4', '3-4']);
    expect(texts('app-live-drawer [aria-checked="true"]')).toEqual(['4']);
    await press('app-live-drawer .pr-seg button:last-child');
    expect(calls).toContainEqual(['rig_connect', { from: input('UMC', 1), to: { kind: 'mic' } }]);
  });

  it('opens the settings of the mixer from the head while the decks run through', async () => {
    await open(vinyl());
    await press('app-prisme-node .tune');
    expect(texts('app-mixer-drawer .name')).toEqual(['Mixing', 'Recording format']);
  });

  it('starts the audio again once it has stopped or failed', async () => {
    await open();
    const status = TestBed.inject(EngineService).status;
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
    expect(texts('.status')).toEqual(['Everything is cabled']);
  });

  it('asks the drivers for what no card stands for, only once told to', async () => {
    const device = { key: 'asio:big', name: 'Big ASIO', backend: 'asio' };
    await open(flx4(), (command) => (command === 'rig_driver_devices' ? [device] : null));
    await press('.bar button[aria-haspopup="menu"]');
    expect(calls.map(([command]) => command)).not.toContain('rig_driver_devices');
    button('Other driver').click();
    await tick();
    expect(texts('.menu button')).toEqual(['Big ASIO ASIO']);
    button('Big ASIO').click();
    await tick();
    expect(calls).toContainEqual(['rig_add_driver', { device }]);
    expect(element().querySelector('.menu')).toBeNull();
  });

  it('cuts a cable from the key in its middle, those of a controller having none', async () => {
    await open();
    const keys = element().querySelectorAll('svg.cables .cut');
    expect(keys).toHaveLength(2);
    keys[0].dispatchEvent(new MouseEvent('click', { bubbles: true }));
    await tick();
    expect(calls.map(([command]) => command)).toContain('rig_disconnect');
  });

  it('asks about a device plugged in, and brings it in once told so', async () => {
    await open({ ...flx4(), offers: [{ key: 'umc', name: 'UMC404HD', part: 'inputs' }] });
    expect(texts('.status')).toEqual(['Plug UMC404HD into the decks?']);
    await press('.bar button.pr-btn--light');
    expect(calls).toContainEqual(['rig_adopt', { device: 'umc' }]);
  });

  it('puts to the schematic what the menu offers, and takes off what is on', async () => {
    await open();
    await press('.bar button[aria-haspopup="menu"]');
    expect(texts('.menu button')).toEqual([
      'Booth output',
      'Microphone input',
      'Aux line input',
      'Recording input',
      'Simulated record to try',
      'Other driver…',
    ]);
    button('Booth').click();
    await tick();
    expect(calls).toContainEqual(['rig_show', { item: 'booth' }]);
    expect(element().querySelector('.menu')).toBeNull();

    const added = flx4();
    await open({ ...added, add: added.add.map((a) => ({ ...a, added: a.item === 'mic' })) });
    await press('.bar button[aria-haspopup="menu"]');
    const mic = element().querySelectorAll<HTMLElement>('.menu button')[1];
    expect(mic.getAttribute('aria-checked')).toBe('true');
    mic.click();
    await tick();
    expect(calls).toContainEqual(['rig_hide', { item: 'mic' }]);
  });

  it('opens the settings of a card from its head, those of the mixer from the mixer', async () => {
    await open();
    await press('app-connection-node .head');
    expect(element().querySelector('app-connection-drawer h3')?.textContent).toContain('DDJ-FLX4');
    expect(calls).toContainEqual(['rig_device', { device: 'DDJ-FLX4' }]);
    expect(texts('app-device-drawer app-connection-choice .name')).toEqual([
      'Driver',
      'Responsiveness',
    ]);
    await press('app-connection-drawer button.done');
    expect(element().querySelector('app-connection-drawer')).toBeNull();
    await press('app-prisme-node .mixer');
    expect(element().querySelector('app-connection-drawer h3')?.textContent).toContain('Mixer');
    expect(texts('app-mixer-drawer .name')).toEqual([
      'Crossfader curve',
      'Master limiter',
      'Talkover',
      'Recording format',
    ]);
  });

  it('times the round trip of the card whose settings are open, on the channels it has', async () => {
    const card = { ...CARD, key: 'UMC', controller: null, inputs: 2 };
    const answers: Record<string, unknown> = {
      rig_device: card,
      measure_latency: { roundTripMs: 7.25, sampleRate: 48000 },
    };
    await open(vinyl(), (command) => answers[command] ?? null);
    await press('app-connection-node .head');
    expect(texts('app-device-drawer option')).toEqual([
      'Out 1',
      'Out 2',
      'Out 3',
      'Out 4',
      'In 1',
      'In 2',
    ]);
    button('Measure').click();
    await tick();
    expect(calls).toContainEqual(['measure_latency', { device: 'UMC', output: 1, input: 1 }]);
    expect(texts('app-device-drawer .pr-chip')).toContain('7.3 ms round trip');
  });

  it('turns the mixing over to a mixer of the DJ’s, or back, where one may be plugged in', async () => {
    await open();
    expect(texts('app-prisme-node .pr-seg button')).toEqual([]);
    await open(vinyl());
    expect(texts('app-prisme-node .pr-seg button')).toEqual(['Prisme', 'Hardware mixer']);
    await press('app-prisme-node .pr-seg button[aria-checked="false"]');
    expect(calls).toContainEqual(['rig_set_mixing', { mixing: 'software' }]);
  });

  it('leaves the keys that would change something alone while a change is applied', async () => {
    let applied!: () => void;
    await open(flx4(), (command) =>
      command === 'rig_reset' ? new Promise((done) => (applied = () => done(null))) : null,
    );
    const resetting = TestBed.inject(RigService).reset();
    fixture.detectChanges();
    expect(button('Add').disabled).toBe(true);
    expect(button('Tidy up').disabled).toBe(true);
    expect(element().getAttribute('aria-busy')).toBe('true');
    applied();
    await resetting;
    fixture.detectChanges();
    expect(button('Add').disabled).toBe(false);
  });

  it('closes with Escape, and with the key that goes back to the decks', async () => {
    await open();
    const navigation = TestBed.inject(NavigationService);
    navigation.openConnections();
    document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }));
    expect(navigation.connections()).toBe(false);
    navigation.openConnections();
    await press('.bar .back');
    expect(navigation.connections()).toBe(false);
  });
});

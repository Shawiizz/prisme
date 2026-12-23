import { TestBed } from '@angular/core/testing';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import type { BackendError } from '../models/backend';
import type { ControlState } from '../models/engine';
import {
  HEADPHONES,
  MASTER,
  cableOf,
  flx4,
  output,
  schematic,
  vinyl,
} from '../../features/connections/connections-fixtures';
import { EngineService } from './engine.service';
import { RigService, headphonesHeard } from './rig.service';

type Call = [command: string, args: Record<string, unknown>];

describe('RigService', () => {
  let calls: Call[];
  afterEach(() => clearMocks());

  /** The backend mocked: the commands asked, answered by `answer` (the ones it does not know
   * succeed). */
  function service(answer: (command: string) => unknown = () => null): RigService {
    calls = [];
    mockIPC((command, args) => {
      calls.push([command, (args ?? {}) as Record<string, unknown>]);
      return answer(command);
    });
    TestBed.inject(EngineService).controls.set({ rig: flx4() } as unknown as ControlState);
    return TestBed.inject(RigService);
  }

  const commands = () => calls.map(([command]) => command);

  it('shows the schematic the backend told, as it tells it', () => {
    const rig = service();
    expect(rig.schematic()).toBe(TestBed.inject(EngineService).controls()!.rig);
    TestBed.inject(EngineService).controls.set({ rig: vinyl() } as unknown as ControlState);
    expect(rig.schematic().mixing).toBe('external');
  });

  it('sends the ends of the cables it lays and cuts', async () => {
    const rig = service();
    const cable = cableOf(HEADPHONES, output('DDJ-FLX4', 0));
    await rig.connect(cable.from, cable.to);
    await rig.disconnect(cable);
    expect(calls).toEqual([
      ['rig_connect', { from: cable.from, to: cable.to }],
      ['rig_disconnect', { from: cable.from, to: cable.to }],
    ]);
  });

  it('lays a cable before it cuts the one it replaces, and keeps that one if it cannot be laid', async () => {
    const rig = service();
    const next = cableOf(MASTER, output('DDJ-FLX4', 1));
    const old = cableOf(MASTER, output('DDJ-FLX4', 0));
    expect(await rig.rewire(next, old)).toBe(true);
    expect(commands()).toEqual(['rig_connect', 'rig_disconnect']);
    expect(calls[1][1]).toEqual({ from: old.from, to: old.to });

    const refusing = service((command) => {
      if (command === 'rig_connect') throw { code: 'other', message: 'these two cannot be joined' };
      return null;
    });
    expect(await refusing.rewire(next, old)).toBe(false);
    expect(commands()).toEqual(['rig_connect']);
    expect(TestBed.inject(EngineService).error()).toBe('these two cannot be joined');
  });

  it('lets go of a change asked while another is being applied, and takes the next one after', async () => {
    let applied!: () => void;
    const rig = service((command) =>
      command === 'rig_set_mixing' ? new Promise((done) => (applied = () => done(null))) : null,
    );
    expect(rig.busy()).toBe(false);
    const first = rig.setMixing('external');
    expect(rig.busy()).toBe(true);
    expect(await rig.setMixing('software')).toBe(false);
    expect(await rig.reset()).toBe(false);
    applied();
    expect(await first).toBe(true);
    expect(rig.busy()).toBe(false);
    expect(commands()).toEqual(['rig_set_mixing']);
    expect(await rig.reset()).toBe(true);
    expect(commands()).toEqual(['rig_set_mixing', 'rig_reset']);
  });

  it('is free again, and says why, when a change fails', async () => {
    const failure: BackendError = { code: 'deviceNotFound', device: 'UMC' };
    const rig = service(() => {
      throw failure;
    });
    expect(await rig.setDriver('umc', 'asio')).toBe(false);
    expect(rig.busy()).toBe(false);
    expect(TestBed.inject(EngineService).error()).toBe('Audio device not found: UMC');
  });

  it('asks for the changes of a device and of the schematic by their commands', async () => {
    const rig = service();
    await rig.show('booth');
    await rig.hide('booth');
    await rig.add('hdmi');
    await rig.adopt('flx4');
    await rig.decline('hdmi');
    await rig.forget('hdmi');
    await rig.setBuffer('umc', 256);
    await rig.place('prisme', { x: 10, y: 20 });
    expect(calls).toEqual([
      ['rig_show', { item: 'booth' }],
      ['rig_hide', { item: 'booth' }],
      ['rig_add', { device: 'hdmi' }],
      ['rig_adopt', { device: 'flx4' }],
      ['rig_decline', { device: 'hdmi' }],
      ['rig_forget', { device: 'hdmi' }],
      ['rig_set_buffer', { device: 'umc', frames: 256 }],
      ['rig_move', { node: 'prisme', x: 10, y: 20 }],
    ]);
  });

  it('moves a node while a change is applied: it is no change of the sound', async () => {
    let applied!: () => void;
    const rig = service((command) =>
      command === 'rig_reset' ? new Promise((done) => (applied = () => done(null))) : null,
    );
    const resetting = rig.reset();
    expect(await rig.place('prisme', { x: 1, y: 2 })).toBe(true);
    applied();
    await resetting;
  });
});

describe('the headphones heard', () => {
  it('are those cabled to a card that is there', () => {
    expect(headphonesHeard(flx4())).toBe(true);
    expect(headphonesHeard(vinyl())).toBe(false);
    expect(headphonesHeard(schematic({}))).toBe(false);
  });

  it('are not those cabled to a card that is away or that the audio does not open', () => {
    const away = flx4();
    expect(
      headphonesHeard({ ...away, problems: [{ kind: 'absent', device: 'DDJ-FLX4', name: 'x' }] }),
    ).toBe(false);
    expect(
      headphonesHeard({ ...away, problems: [{ kind: 'unused', device: 'DDJ-FLX4', name: 'x' }] }),
    ).toBe(false);
    const broken = { ...away, cables: away.cables.map((c) => ({ ...c, broken: true })) };
    expect(headphonesHeard(broken)).toBe(false);
  });
});

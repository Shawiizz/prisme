import { TestBed } from '@angular/core/testing';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import type { BackendError, RigCable } from '../models/backend';
import type { ControlState } from '../models/engine';
import { CABLED, PLUGGED, output, schematic } from '../../features/connections/patch-fixtures';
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
    TestBed.inject(EngineService).controls.set({
      rig: schematic(PLUGGED),
    } as unknown as ControlState);
    return TestBed.inject(RigService);
  }

  const commands = () => calls.map(([command]) => command);

  it('shows the schematic the backend told, as it tells it', () => {
    const rig = service();
    expect(rig.schematic()).toBe(TestBed.inject(EngineService).controls()!.rig);
    const told = { rig: schematic(PLUGGED, CABLED) };
    TestBed.inject(EngineService).controls.set(told as unknown as ControlState);
    expect(rig.schematic().heard).toBe(true);
  });

  it('sends the ends of the cables it lays and cuts', async () => {
    const rig = service();
    const cable: RigCable = { from: { kind: 'headphones' }, to: output('flx4') };
    await rig.connect(cable.from, cable.to);
    await rig.disconnect(cable);
    expect(calls).toEqual([
      ['rig_connect', { from: cable.from, to: cable.to }],
      ['rig_disconnect', { from: cable.from, to: cable.to }],
    ]);
  });

  it('lays a cable before it cuts the one it replaces, and keeps that one if it cannot be laid', async () => {
    const rig = service();
    const next: RigCable = { from: { kind: 'master' }, to: output('flx4', 1) };
    const old: RigCable = { from: { kind: 'master' }, to: output('flx4') };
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
      command === 'rig_simulate' ? new Promise((done) => (applied = () => done(null))) : null,
    );
    expect(rig.busy()).toBe(false);
    const first = rig.simulate(true);
    expect(rig.busy()).toBe(true);
    expect(await rig.simulate(false)).toBe(false);
    expect(await rig.forget('umc')).toBe(false);
    applied();
    expect(await first).toBe(true);
    expect(rig.busy()).toBe(false);
    expect(commands()).toEqual(['rig_simulate']);
    expect(await rig.forget('umc')).toBe(true);
    expect(commands()).toEqual(['rig_simulate', 'rig_forget']);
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
    await rig.simulate(true);
    await rig.tidy();
    await rig.forget('hdmi');
    await rig.setBuffer('umc', 256);
    await rig.place('prisme', { x: 10, y: 20 });
    expect(calls).toEqual([
      ['rig_simulate', { shown: true }],
      ['rig_tidy', {}],
      ['rig_forget', { device: 'hdmi' }],
      ['rig_set_buffer', { device: 'umc', frames: 256 }],
      ['rig_move', { node: 'prisme', x: 10, y: 20 }],
    ]);
  });

  it('moves a node while a change is applied: it is no change of the sound', async () => {
    let applied!: () => void;
    const rig = service((command) =>
      command === 'rig_simulate' ? new Promise((done) => (applied = () => done(null))) : null,
    );
    const simulating = rig.simulate(true);
    expect(await rig.place('prisme', { x: 1, y: 2 })).toBe(true);
    applied();
    await simulating;
  });
});

describe('the headphones heard', () => {
  it('are those cabled to a card that is there and opened', () => {
    expect(headphonesHeard(schematic(PLUGGED, CABLED))).toBe(true);
    expect(headphonesHeard(schematic(PLUGGED, [['master', 'speakers']]))).toBe(false);
    const away = PLUGGED.map((n) => ({ ...n, present: false }));
    expect(headphonesHeard(schematic(away, CABLED))).toBe(false);
  });
});

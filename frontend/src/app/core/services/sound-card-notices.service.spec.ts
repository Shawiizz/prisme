import { TestBed } from '@angular/core/testing';
import { emit } from '@tauri-apps/api/event';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { schematic } from '../../features/connections/connections-fixtures';
import { NoticeService } from '../../shared/notice/notice';
import type { AudioState, DeviceOffer } from '../models/backend';
import type { ControlState } from '../models/engine';
import { EngineService } from './engine.service';
import { NavigationService } from './navigation.service';
import { SoundCardNoticesService } from './sound-card-notices.service';

describe('SoundCardNoticesService', () => {
  let calls: [string, unknown][];
  let engine: EngineService;
  let notices: NoticeService;
  const UMC: DeviceOffer = { key: 'umc', name: 'UMC404HD', part: 'sound' };

  /** What the backend tells, the services started on it. */
  function told(offers: DeviceOffer[], audio: Partial<AudioState> = {}) {
    engine.controls.set({
      rig: schematic({ offers }),
      audio: { info: null, asked: null, busy: null, ...audio },
    } as unknown as ControlState);
    TestBed.tick();
  }

  beforeEach(() => {
    calls = [];
    mockIPC(
      (command, args) => {
        calls.push([command, args]);
        return null;
      },
      { shouldMockEvents: true },
    );
    engine = TestBed.inject(EngineService);
    notices = TestBed.inject(NoticeService);
    engine.controls.set({
      rig: schematic({}),
      audio: { info: null, asked: null, busy: null },
    } as unknown as ControlState);
    TestBed.inject(SoundCardNoticesService).start();
    TestBed.tick();
  });
  afterEach(() => clearMocks());

  it('asks about a device that would do better than what is there, and brings it in on yes', async () => {
    told([UMC]);
    const asked = notices.shown()!;
    expect(asked.text).toBe('Play on UMC404HD?');
    expect(asked.actions!.map((a) => a.label)).toEqual(['Yes', 'No']);
    asked.actions![0].run();
    await new Promise((done) => setTimeout(done));
    expect(calls).toEqual([['rig_adopt', { device: 'umc' }]]);
  });

  it('leaves the device out of the wiring on no', async () => {
    told([UMC]);
    notices.shown()!.actions![1].run();
    await new Promise((done) => setTimeout(done));
    expect(calls).toEqual([['rig_decline', { device: 'umc' }]]);
  });

  it('takes the question back once it is answered elsewhere', () => {
    told([UMC]);
    expect(notices.shown()).not.toBeNull();
    told([]);
    expect(notices.shown()).toBeNull();
  });

  it('asks once for a device while nothing about it changes, and about another when one comes', () => {
    told([UMC]);
    notices.close();
    // what the backend tells of other things leaves the schematic as it was
    engine.controls.update((c) => ({ ...c!, audio: { ...c!.audio } }));
    TestBed.tick();
    expect(notices.shown()).toBeNull();
    told([{ key: 'big', name: 'Big', part: 'inputs' }]);
    expect(notices.shown()?.text).toBe('Plug Big into the decks?');
  });

  it('does not ask over the connections, where it asks itself, and asks again when they close', () => {
    const navigation = TestBed.inject(NavigationService);
    navigation.openConnections();
    told([UMC]);
    expect(notices.shown()).toBeNull();
    navigation.closeConnections();
    TestBed.tick();
    expect(notices.shown()?.text).toBe('Play on UMC404HD?');
    navigation.openConnections();
    TestBed.tick();
    expect(notices.shown()).toBeNull();
  });

  it('tells where the sound went by itself', async () => {
    await emit('sound-moved', 'DDJ-FLX4');
    expect(notices.shown()?.text).toBe('The sound plays on DDJ-FLX4');
  });

  it('tells a card another program holds, and when it is free again', () => {
    told([], { busy: 'UMC404HD', info: { device: 'Speakers' } as AudioState['info'] });
    expect(notices.shown()?.text).toBe('UMC404HD is used by another program');
    expect(notices.shown()?.detail).toContain('Speakers');
    told([]);
    expect(notices.shown()?.text).toBe('UMC404HD is free');
  });
});

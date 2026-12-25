import { TestBed } from '@angular/core/testing';
import { emit } from '@tauri-apps/api/event';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import {
  CABLED,
  PLUGGED,
  control,
  output,
  schematic,
} from '../../features/connections/patch-fixtures';
import { NoticeService } from '../../shared/notice/notice';
import type { ControllerCabled, Schematic } from '../models/backend';
import type { ControlState } from '../models/engine';
import { EngineService } from '../services/engine.service';
import { NavigationService } from '../services/navigation.service';
import { ControllerService } from './controller.service';

describe('a controller plugged in', () => {
  afterEach(() => clearMocks());

  /** What the DJ is told of a DDJ-FLX4 opened, wired as in `rig`. */
  async function opened(rig: Schematic) {
    mockIPC(() => [], { shouldMockEvents: true });
    TestBed.inject(EngineService).controls.set({ rig } as unknown as ControlState);
    await TestBed.inject(ControllerService).start();
    await emit('controller-plugged', {
      kind: 'opened',
      device: 'DDJ-FLX4',
      model: 'Pioneer DDJ-FLX4',
    });
    return TestBed.inject(NoticeService).shown()!;
  }

  it('is ready once it is cabled', async () => {
    const notice = await opened(schematic(PLUGGED, CABLED));
    expect([notice.text, notice.detail]).toEqual(['Pioneer DDJ-FLX4 connected', 'Ready to play']);
    expect(notice.actions?.map((a) => a.label)).toEqual(['Do not use it']);
  });

  it('is taken to the connections while it drives nothing', async () => {
    const notice = await opened(schematic(PLUGGED));
    expect(notice.detail).toBeUndefined();
    expect(notice.actions?.map((a) => a.label)).toEqual(['Connections', 'Do not use it']);
    notice.actions![0].run();
    expect(TestBed.inject(NavigationService).connections()).toBe(true);
  });
});

describe('a controller met for the first time', () => {
  afterEach(() => clearMocks());

  const wired: ControllerCabled = {
    model: 'Pioneer DDJ-FLX4',
    cables: [
      { from: control({ kind: 'deck', deck: 0 }), to: { kind: 'deck', deck: 0 } },
      { from: control({ kind: 'deck', deck: 1 }), to: { kind: 'deck', deck: 1 } },
      { from: control({ kind: 'deck', deck: 2 }), to: { kind: 'deck', deck: 2 } },
      { from: control({ kind: 'mixer' }), to: { kind: 'mixer' } },
      { from: { kind: 'master' }, to: output('flx4') },
      { from: { kind: 'headphones' }, to: output('flx4', 1) },
    ],
  };

  it('is told with what it was cabled to, which can be undone', async () => {
    const calls: [string, unknown][] = [];
    let cabled: ControllerCabled[] = [];
    mockIPC(
      (command, args) => {
        calls.push([command, args]);
        return command === 'controllers_cabled' ? cabled : [];
      },
      { shouldMockEvents: true },
    );
    TestBed.inject(EngineService).controls.set({
      rig: schematic(PLUGGED),
      preferences: { dj: { deckCount: 2 } },
    } as unknown as ControlState);
    await TestBed.inject(ControllerService).start();
    const notices = TestBed.inject(NoticeService);
    expect(notices.shown()).toBeNull();

    cabled = [wired];
    await emit('controllers-cabled');
    await vi.waitFor(() => expect(notices.shown()).not.toBeNull());
    const notice = notices.shown()!;
    expect(notice.text).toBe('Pioneer DDJ-FLX4 cabled');
    expect(notice.detail).toBe('Decks A, B · Mixing · Speakers · Headphones');
    expect(notice.actions?.map((a) => a.label)).toEqual(['Connections', 'Undo']);
    notice.actions![1].run();
    expect(calls.at(-1)).toEqual(['rig_cut', { cables: wired.cables }]);

    TestBed.inject(NavigationService).openConnections();
    await emit('controllers-cabled');
    await vi.waitFor(() => expect(notices.shown()).not.toBe(notice));
    expect(notices.shown()!.actions?.map((a) => a.label)).toEqual(['Undo']);
  });
});

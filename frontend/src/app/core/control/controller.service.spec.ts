import { TestBed } from '@angular/core/testing';
import { emit } from '@tauri-apps/api/event';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { CABLED, PLUGGED, schematic } from '../../features/connections/patch-fixtures';
import { NoticeService } from '../../shared/notice/notice';
import type { Schematic } from '../models/backend';
import type { ControlState } from '../models/engine';
import { EngineService } from '../services/engine.service';
import { NavigationService } from '../services/navigation.service';
import { ControllerService } from './controller.service';

describe('a controller plugged in', () => {
  afterEach(() => clearMocks());

  /** What the DJ is told of a DDJ-FLX4 opened, wired as in `rig`. */
  async function opened(rig: Schematic) {
    mockIPC((command) => (command === 'waiting_controllers' ? [] : null), {
      shouldMockEvents: true,
    });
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

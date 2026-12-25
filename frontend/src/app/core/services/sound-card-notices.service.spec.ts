import { TestBed } from '@angular/core/testing';
import { NoticeService } from '../../shared/notice/notice';
import type { ControlState } from '../models/engine';
import { EngineService } from './engine.service';
import { SoundCardNoticesService } from './sound-card-notices.service';

describe('SoundCardNoticesService', () => {
  it('tells a card another program holds, and when it is free again', () => {
    const notices = TestBed.inject(NoticeService);
    const told = (busy: string | null) => {
      const audio = { info: null, asked: null, busy };
      TestBed.inject(EngineService).controls.set({ audio } as unknown as ControlState);
      TestBed.tick();
    };
    told(null);
    TestBed.inject(SoundCardNoticesService).start();
    TestBed.tick();
    expect(notices.shown()).toBeNull();
    told('UMC404HD');
    expect(notices.shown()?.text).toBe('UMC404HD is used by another program');
    told(null);
    expect(notices.shown()?.text).toBe('UMC404HD is free');
  });
});

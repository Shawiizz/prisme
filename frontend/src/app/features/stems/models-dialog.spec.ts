import { TestBed } from '@angular/core/testing';
import { clearMocks } from '@tauri-apps/api/mocks';
import { mockBackend } from '../../core/backend-mock';
import { ControlState } from '../../core/models/engine';
import { EngineService } from '../../core/services/engine.service';
import { StemsService } from '../../core/services/stems.service';
import { ModelsDialog } from './models-dialog';

describe('ModelsDialog', () => {
  beforeEach(() => mockBackend(() => undefined));
  afterEach(() => clearMocks());

  function opened(downloading: number | null) {
    const choice = { bytesLeft: 456_000_000 };
    const told = {
      stems: { reach: 'none', downloading, quality: choice, fast: choice, suggestFast: false },
    };
    TestBed.inject(EngineService).controls.set(told as unknown as ControlState);
    TestBed.inject(StemsService).offered.set(true);
    const fixture = TestBed.createComponent(ModelsDialog);
    fixture.detectChanges();
    const keys = () =>
      Array.from(
        (fixture.nativeElement as HTMLElement).querySelectorAll<HTMLButtonElement>(
          '.pr-dialog__foot button',
        ),
      );
    return { fixture, keys, labels: () => keys().map((key) => key.textContent!.trim()) };
  }

  it('offers to cancel only while a download runs, beside going on in the background', () => {
    expect(opened(0.07).labels()).toEqual(['Cancel', 'Go on in the background']);
  });

  it('offers to cancel nothing before a choice is downloaded', () => {
    expect(opened(null).labels()).toEqual(['Not now', 'Download']);
  });

  it('cancels the download without closing, for the choice to come back', () => {
    const { keys } = opened(0.07);
    const cancel = vi.spyOn(TestBed.inject(StemsService), 'cancelDownload');
    keys()[0].click();
    expect(cancel).toHaveBeenCalledTimes(1);
    expect(TestBed.inject(StemsService).offered()).toBe(true);
  });
});

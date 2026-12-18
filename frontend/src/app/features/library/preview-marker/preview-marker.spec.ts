import { TestBed } from '@angular/core/testing';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { ControlState } from '../../../core/models/engine';
import { EngineService } from '../../../core/services/engine.service';
import { PreviewService } from '../../../core/services/preview.service';
import { PreviewMarker } from './preview-marker';
import type { EngineStatus, PreviewTrack } from '../../../core/models/backend';

describe('PreviewMarker', () => {
  beforeEach(() => mockIPC(() => undefined));
  afterEach(() => {
    vi.restoreAllMocks();
    clearMocks();
  });

  function shown(bare = false) {
    const engine = TestBed.inject(EngineService);
    const seek = vi.spyOn(TestBed.inject(PreviewService), 'seek').mockResolvedValue(true);
    const fixture = TestBed.createComponent(PreviewMarker);
    fixture.componentRef.setInput('bare', bare);
    fixture.detectChanges();
    const host = fixture.nativeElement as HTMLElement;
    const previewAt = (positionS: number) => {
      const track = { id: 3 } as PreviewTrack;
      engine.controls.set({ preview: { track, opening: null } } as ControlState);
      engine.status.set({
        preview: { id: 3, positionS, durationS: 240, waiting: false },
      } as EngineStatus);
      fixture.detectChanges();
    };
    return { host, seek, previewAt, line: () => host.querySelector<HTMLElement>('.line') };
  }

  it('draws no line before the engine reports the preview', () => {
    expect(shown().line()).toBeNull();
  });

  it('puts the line where the preview is in its track, as a percentage of the cell', () => {
    const { line, previewAt } = shown();
    previewAt(60);
    expect(line()?.style.left).toBe('25%');
    previewAt(240);
    expect(line()?.style.left).toBe('100%');
  });

  it('has a baseline for a track without a waveform only', () => {
    expect(shown(true).host.classList).toContain('bare');
    expect(shown().host.classList).not.toContain('bare');
  });

  it('seeks the preview to where it is clicked, which the row does not see', () => {
    const { host, seek } = shown();
    host.getBoundingClientRect = () => ({ left: 100, width: 200 }) as DOMRect;
    const reached = vi.fn();
    host.parentElement!.addEventListener('click', reached);
    host.dispatchEvent(new MouseEvent('click', { clientX: 250, bubbles: true }));
    expect(seek).toHaveBeenCalledExactlyOnceWith(0.75);
    expect(reached).not.toHaveBeenCalled();
  });
});

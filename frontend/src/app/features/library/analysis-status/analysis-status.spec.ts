import { signal } from '@angular/core';
import { TestBed } from '@angular/core/testing';
import { LibraryService } from '../../../core/services/library.service';
import type { AnalysisProgress } from '../../../core/models/backend';
import { AnalysisStatus } from './analysis-status';

describe('AnalysisStatus', () => {
  const running: AnalysisProgress = {
    total: 8,
    done: 2,
    failed: 0,
    running: true,
    paused: false,
    manualPause: false,
  };

  function shown(progress: Partial<AnalysisProgress> = {}) {
    const told = signal({ ...running, ...progress });
    const asked: boolean[] = [];
    TestBed.configureTestingModule({
      providers: [
        {
          provide: LibraryService,
          useValue: {
            progress: told,
            setAnalysisPaused: (paused: boolean) => {
              asked.push(paused);
              return Promise.resolve(true);
            },
          },
        },
      ],
    });
    const fixture = TestBed.createComponent(AnalysisStatus);
    fixture.detectChanges();
    const element = fixture.nativeElement as HTMLElement;
    const button = () => element.querySelector('button');
    const show = (changes: Partial<AnalysisProgress>) => {
      told.update((p) => ({ ...p, ...changes }));
      fixture.detectChanges();
    };
    return { element, button, asked, show };
  }

  it('shows how far the analysis is, and nothing once it is over', () => {
    const { button, show } = shown();
    expect(button()?.textContent).toContain('Analysing 2 / 8');
    show({ total: 0 });
    expect(button()?.textContent).toContain('Looking for new files');
    show({ paused: true, total: 8 });
    expect(button()?.textContent).toContain('Analysis paused 2 / 8');
    show({ running: false });
    expect(button()).toBeNull();
  });

  it('pauses the analysis on a click, and resumes it on the next', () => {
    const { button, asked, show } = shown();
    expect(button()?.title).toBe('Pause the analysis');
    expect(button()?.getAttribute('aria-pressed')).toBe('false');
    button()?.click();
    show({ manualPause: true, paused: true });
    expect(button()?.title).toBe('Resume the analysis');
    expect(button()?.getAttribute('aria-pressed')).toBe('true');
    expect(button()?.querySelector('.glyph')?.classList).toContain('play');
    button()?.click();
    expect(asked).toEqual([true, false]);
  });

  it('shows the pause as it is whatever holds the analysis back', () => {
    const { button, show } = shown({ paused: true });
    expect(button()?.querySelector('.glyph')?.classList).not.toContain('play');
    expect(button()?.title).toBe('Pause the analysis');
    show({ manualPause: true });
    expect(button()?.querySelector('.glyph')?.classList).toContain('play');
  });

  it('is for the pointer only: no focus to take, and Space and Enter do nothing', () => {
    const { button, asked } = shown();
    const status = button()!;
    expect(status.tabIndex).toBe(-1);
    const pressed = new MouseEvent('mousedown', { bubbles: true, cancelable: true });
    status.dispatchEvent(pressed);
    expect(pressed.defaultPrevented).toBe(true);
    for (const code of ['Space', 'Enter']) {
      status.dispatchEvent(new KeyboardEvent('keydown', { code, bubbles: true }));
      status.dispatchEvent(new KeyboardEvent('keyup', { code, bubbles: true }));
    }
    expect(asked).toEqual([]);
  });
});

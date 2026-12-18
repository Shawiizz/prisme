import { TestBed } from '@angular/core/testing';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { PreviewService } from '../../../core/services/preview.service';
import { PreviewKey } from './preview-key';

describe('PreviewKey', () => {
  beforeEach(() => mockIPC(() => undefined));
  afterEach(() => {
    vi.restoreAllMocks();
    clearMocks();
  });

  function shown(previewed = false) {
    const preview = TestBed.inject(PreviewService);
    const play = vi.spyOn(preview, 'play').mockResolvedValue(true);
    const stop = vi.spyOn(preview, 'stop').mockResolvedValue(true);
    const fixture = TestBed.createComponent(PreviewKey);
    fixture.componentRef.setInput('path', 'C:/Music/a.mp3');
    fixture.componentRef.setInput('previewed', previewed);
    fixture.detectChanges();
    const key = (fixture.nativeElement as HTMLElement).querySelector('button')!;
    return { key, play, stop };
  }

  /** A mouse event that bubbles, as the row above the key would see it. */
  function seenOnRow(key: HTMLElement, type: string) {
    const reached = vi.fn();
    key.parentElement!.addEventListener(type, reached);
    const event = new MouseEvent(type, { bubbles: true, cancelable: true });
    key.dispatchEvent(event);
    return { event, reached };
  }

  it('previews its track on a click, which the row does not see', () => {
    const { key, play, stop } = shown();
    const { reached } = seenOnRow(key, 'click');
    expect(play).toHaveBeenCalledExactlyOnceWith('C:/Music/a.mp3');
    expect(stop).not.toHaveBeenCalled();
    expect(reached).not.toHaveBeenCalled();
  });

  it('asks again on each click, whether or not its track is previewed', () => {
    const { key, play } = shown(true);
    key.click();
    key.click();
    expect(play).toHaveBeenCalledTimes(2);
  });

  it('stops the preview on a right click, without the row menu', () => {
    const { key, play, stop } = shown(true);
    const { event, reached } = seenOnRow(key, 'contextmenu');
    expect(stop).toHaveBeenCalledOnce();
    expect(play).not.toHaveBeenCalled();
    expect(event.defaultPrevented).toBe(true);
    expect(reached).not.toHaveBeenCalled();
  });

  it('does not let a double click load the track', () => {
    const { key } = shown();
    expect(seenOnRow(key, 'dblclick').reached).not.toHaveBeenCalled();
  });

  it('is lit while its track is previewed, and named', () => {
    expect(shown(true).key.getAttribute('aria-pressed')).toBe('true');
    expect(shown(true).key.classList).toContain('is-on');
    const idle = shown().key;
    expect(idle.getAttribute('aria-pressed')).toBe('false');
    expect(idle.getAttribute('aria-label')).toBeTruthy();
  });
});

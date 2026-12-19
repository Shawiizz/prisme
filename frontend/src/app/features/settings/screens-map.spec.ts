import { TestBed } from '@angular/core/testing';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import type { Screen } from '../../core/models/backend';
import { ControlState } from '../../core/models/engine';
import { EngineService } from '../../core/services/engine.service';
import { ScreensService } from '../../core/services/screens.service';
import { ScreensMap } from './screens-map';

const screen = (id: string, x: number, y: number, main = false): Screen => ({
  id,
  name: id,
  x,
  y,
  width: 1920,
  height: 1080,
  main,
});

describe('ScreensMap', () => {
  afterEach(() => clearMocks());

  async function shown(chosen: string | null) {
    const calls: { cmd: string; args: unknown }[] = [];
    mockIPC((cmd, args) => {
      calls.push({ cmd, args });
      return cmd === 'list_screens' ? [] : undefined;
    });
    TestBed.inject(EngineService).controls.set({
      preferences: { ui: { decksScreen: chosen } },
    } as unknown as ControlState);
    TestBed.inject(ScreensService).screens.set([
      screen('main', 0, 0, true),
      screen('right', 1920, 0),
    ]);
    const fixture = TestBed.createComponent(ScreensMap);
    fixture.detectChanges();
    const element = fixture.nativeElement as HTMLElement;
    const boxes = () => Array.from(element.querySelectorAll<HTMLButtonElement>('.screen'));
    return { fixture, element, boxes, calls };
  }

  it('draws each screen numbered, with its size, side by side as the system lays them', async () => {
    const { boxes } = await shown(null);
    expect(boxes().map((b) => b.querySelector('.number')?.textContent)).toEqual(['1', '2']);
    expect(boxes().map((b) => b.querySelector('.size')?.textContent)).toEqual([
      '1920 × 1080',
      '1920 × 1080',
    ]);
    expect(parseInt(boxes()[1].style.left)).toBeGreaterThan(parseInt(boxes()[0].style.left));
    expect(boxes()[1].style.top).toBe(boxes()[0].style.top);
  });

  it('leaves out the screen the main window is on, and lights the one chosen', async () => {
    const { boxes } = await shown('right');
    expect(boxes()[0].disabled).toBe(true);
    expect(boxes()[0].textContent).toContain('Prisme');
    expect(boxes()[1].disabled).toBe(false);
    expect(boxes()[1].getAttribute('aria-checked')).toBe('true');
    expect(boxes()[1].textContent).toContain('Decks');
  });

  it('chooses a screen with a click, and none with its button', async () => {
    const { element, boxes, calls } = await shown('right');
    boxes()[1].click();
    expect(calls[0]).toEqual({ cmd: 'set_decks_screen', args: { screen: 'right' } });
    element.querySelector<HTMLButtonElement>('.pr-btn')!.click();
    expect(calls.filter((c) => c.cmd === 'set_decks_screen').at(-1)?.args).toEqual({
      screen: null,
    });
  });

  it('has nothing to choose with no screen chosen but a button that does nothing', async () => {
    const { element } = await shown(null);
    expect(element.querySelector<HTMLButtonElement>('.pr-btn')!.disabled).toBe(true);
  });
});

import { TestBed } from '@angular/core/testing';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import type { Screen } from '../models/backend';
import { ControlState } from '../models/engine';
import { EngineService } from './engine.service';
import { NavigationService } from './navigation.service';
import { ScreensService, numbered } from './screens.service';

const screen = (id: string, x: number, y: number, main = false): Screen => ({
  id,
  name: id,
  x,
  y,
  width: 1920,
  height: 1080,
  main,
});

describe('numbered', () => {
  it('counts the screens from the top, then from the left', () => {
    const screens = [screen('right', 1920, 0), screen('under', 0, 1080), screen('left', 0, 0)];
    expect(numbered(screens).map(({ screen, number }) => [screen.id, number])).toEqual([
      ['right', 2],
      ['under', 3],
      ['left', 1],
    ]);
  });
});

describe('ScreensService', () => {
  afterEach(() => clearMocks());

  function service(chosen: string | null, plugged: Screen[]) {
    const calls: { cmd: string; args: unknown }[] = [];
    mockIPC((cmd, args) => {
      calls.push({ cmd, args });
      return cmd === 'list_screens' ? plugged : undefined;
    });
    TestBed.inject(EngineService).controls.set({
      preferences: { ui: { decksScreen: chosen } },
    } as unknown as ControlState);
    return { screens: TestBed.inject(ScreensService), calls };
  }

  it('opens the decks window on the screen chosen, once it knows it is plugged in', async () => {
    const { screens, calls } = service('right', [
      screen('left', 0, 0, true),
      screen('right', 1920, 0),
    ]);
    await screens.show();
    expect(calls.map((c) => c.cmd)).toEqual(['list_screens', 'set_decks_open']);
    expect(calls[1].args).toEqual({ open: true });
  });

  it('points to the settings when no screen is chosen, or the one chosen is gone', async () => {
    const navigation = TestBed.inject(NavigationService);
    for (const chosen of [null, 'unplugged']) {
      navigation.closeSettings();
      const { screens, calls } = service(chosen, [screen('left', 0, 0, true)]);
      await screens.show();
      expect(navigation.settings()).toEqual({
        category: 'interface',
        setting: 'interface.decksScreen',
      });
      expect(calls.map((c) => c.cmd)).toEqual(['list_screens']);
    }
  });

  it('knows a screen chosen is gone only once the screens are known', async () => {
    const { screens } = service('right', [screen('left', 0, 0, true)]);
    expect(screens.gone()).toBe(true);
    await screens.look();
    expect(screens.gone()).toBe(true);
    TestBed.inject(EngineService).controls.set({
      preferences: { ui: { decksScreen: 'left' } },
    } as unknown as ControlState);
    expect(screens.gone()).toBe(false);
  });

  it('closes the window when it is open, else shows it', async () => {
    const { screens, calls } = service('right', [screen('right', 1920, 0)]);
    screens.open.set(true);
    await screens.toggle();
    expect(calls).toEqual([{ cmd: 'set_decks_open', args: { open: false } }]);
    screens.open.set(false);
    await screens.toggle();
    expect(calls.at(-1)).toEqual({ cmd: 'set_decks_open', args: { open: true } });
  });

  it('chooses a screen, or none, and looks again', async () => {
    const { screens, calls } = service(null, [screen('right', 1920, 0)]);
    await screens.choose('right');
    await screens.choose(null);
    expect(calls.map((c) => [c.cmd, c.args])).toEqual([
      ['set_decks_screen', { screen: 'right' }],
      ['list_screens', {}],
      ['set_decks_screen', { screen: null }],
      ['list_screens', {}],
    ]);
  });
});

import { TestBed } from '@angular/core/testing';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { ControlService } from '../control/control.service';
import { KeyboardService } from './keyboard.service';
import { tellPreferences } from '../services/preferences.service';
import type { Preferences } from '../models/backend';

describe('KeyboardService', () => {
  afterEach(() => {
    clearMocks();
    vi.restoreAllMocks();
    document.body.replaceChildren();
  });

  it('leaves a key pressed in a dialog to the dialog, and every key once it is gone', async () => {
    mockIPC(() => undefined);
    const load = { code: 'Enter', control: 'library.load', everywhere: false, inUse: true };
    tellPreferences({ shortcuts: [load] } as unknown as Preferences);
    const applied: string[] = [];
    vi.spyOn(TestBed.inject(ControlService), 'act').mockImplementation(
      (id, value) => void (value && applied.push(id)),
    );
    await TestBed.inject(KeyboardService).start();
    document.body.innerHTML = `<button id="page"></button>
      <div role="alertdialog" aria-modal="true"><button id="no"></button></div>`;
    const enter = (on: string) =>
      document
        .getElementById(on)!
        .dispatchEvent(new KeyboardEvent('keydown', { code: 'Enter', bubbles: true }));

    enter('no');
    expect(applied).toEqual([]);
    enter('page');
    expect(applied).toEqual(['library.load']);

    TestBed.resetTestingModule();
    enter('page');
    expect(applied).toEqual(['library.load']);
  });
});

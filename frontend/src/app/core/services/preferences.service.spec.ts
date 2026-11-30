import { TestBed } from '@angular/core/testing';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { loadPreferences, PreferencesService } from './preferences.service';
import type { Preferences } from '../models/backend';

const preferences = (ui: Partial<Preferences['ui']>) =>
  ({
    ui: { language: null, phoneTouch: null, startFullscreen: false, decksScreen: null, ...ui },
  }) as Preferences;

describe('loadPreferences', () => {
  afterEach(() => clearMocks());

  it('reads the preferences the backend keeps', async () => {
    const kept = preferences({ phoneTouch: true });
    mockIPC((command) => (command === 'get_preferences' ? kept : null));
    await loadPreferences();
    expect(TestBed.inject(PreferencesService).ui()).toEqual(kept.ui);
  });
});

import { Component } from '@angular/core';
import { ComponentFixture, TestBed } from '@angular/core/testing';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { ControlState } from '../../core/models/engine';
import { EngineService } from '../../core/services/engine.service';
import { LibraryService } from '../../core/services/library.service';
import { NavigationService } from '../../core/services/navigation.service';
import { IDLE_MS, PhoneBrowse } from './phone-browse';
import { LayerService } from '../../core/services/layer.service';
import { schematic } from '../connections/patch-fixtures';
import type { EngineStatus, LibraryView } from '../../core/models/backend';

@Component({ selector: 'app-phone-decks', template: '' })
class Decks {}

@Component({ selector: 'app-settings-dialog', template: '' })
class Page {}

@Component({ selector: 'app-phone-library', template: '' })
class Library {}

describe('Phone', () => {
  let fixture: ComponentFixture<unknown>;
  let navigation: NavigationService;
  let browse: PhoneBrowse;
  afterEach(() => {
    clearMocks();
    vi.unstubAllGlobals();
    vi.useRealTimers();
  });

  beforeEach(async () => {
    vi.useFakeTimers();
    // the canvases' sizes are watched from the module's load, which the test runner cannot do
    vi.stubGlobal(
      'ResizeObserver',
      class {
        observe() {}
        unobserve() {}
        disconnect() {}
      },
    );
    // without motion, a sheet closed goes at once
    vi.stubGlobal('matchMedia', () => ({ matches: true }));
    const { Phone } = await import('./phone');
    const { PhoneDecks } = await import('./phone-decks');
    const { PhoneLibrary } = await import('./phone-library');
    const { PhoneSettings } = await import('./phone-settings');
    const { SettingsDialog } = await import('../settings/settings-dialog');
    mockIPC(() => null);
    TestBed.overrideComponent(Phone, {
      remove: { imports: [PhoneDecks, PhoneLibrary] },
      add: { imports: [Decks, Library] },
    });
    TestBed.overrideComponent(PhoneSettings, {
      remove: { imports: [SettingsDialog] },
      add: { imports: [Page] },
    });
    const told = {
      audio: { info: null },
      rig: schematic(),
      routing: { recordOptions: [] },
      controllers: { canLearn: false, controllers: [] },
      preferences: { ui: {}, dj: { pitchRange: 0.08, quantize: false } },
      folders: { folders: [] },
      mixer: { knobs: { crossfader: { at: 0.5, home: 0.5 } } },
    };
    TestBed.inject(EngineService).controls.set(told as unknown as ControlState);
    navigation = TestBed.inject(NavigationService);
    fixture = TestBed.createComponent(Phone);
    browse = fixture.debugElement.injector.get(PhoneBrowse);
    fixture.detectChanges();
  });

  const element = () => fixture.nativeElement as HTMLElement;
  /** What a controller, a key or the palette did, as the backend tells it. */
  const done = (id: string) => {
    navigation.done(id);
    fixture.detectChanges();
  };
  const sheet = (name: string) => element().querySelector(`section[aria-label="${name}"]`);
  const libraryUp = () => sheet('Library') !== null;
  const settingsUp = () => sheet('Settings') !== null;
  const touch = (selector: string) => {
    element().querySelector<HTMLElement>(selector)!.click();
    fixture.detectChanges();
  };

  it('has no tab bar: the decks, and a menu for what is touched before the set', () => {
    expect(element().querySelector('nav.tabs')).toBeNull();
    expect(element().querySelector('app-phone-decks')).not.toBeNull();
    expect(element().querySelector('button.menu')).not.toBeNull();
  });

  it('stays on the decks and asks for the connections while no output is cabled', () => {
    const engine = TestBed.inject(EngineService);
    expect(element().querySelector('.is-asking')).toBeNull();
    engine.status.set({ audioRunning: true, decks: [] } as unknown as EngineStatus);
    fixture.detectChanges();
    expect(navigation.connections()).toBe(false);
    touch('.strip .is-asking');
    expect(navigation.connections()).toBe(true);
    const heard = schematic([], [], { heard: true });
    engine.controls.update((told) => ({ ...told!, rig: heard }));
    fixture.detectChanges();
    expect(element().querySelector('.is-asking')).toBeNull();
  });

  it('raises the list when the knob goes through the tracks, and lets it go once it rests', () => {
    done('deck1.play');
    done('mixer.crossfader');
    expect(browse.open()).toBe(false);
    done('library.browse');
    expect(browse.open()).toBe(true);
    expect(libraryUp()).toBe(false);
    vi.advanceTimersByTime(IDLE_MS);
    expect(browse.open()).toBe(false);
  });

  it('keeps the list up while the knob keeps turning', () => {
    done('library.browse');
    vi.advanceTimersByTime(IDLE_MS - 1);
    done('library.next');
    vi.advanceTimersByTime(IDLE_MS - 1);
    expect(browse.open()).toBe(true);
  });

  it('lets the list go once a track is loaded from it', () => {
    done('library.browse');
    done('library.double2');
    done('library.preview.stop');
    expect(browse.open()).toBe(true);
    done('library.load1');
    expect(browse.open()).toBe(false);
  });

  it('lets the list go when the knob turns on past the top, back up once it turns down', () => {
    done('library.browse');
    done('library.browse.past');
    expect(browse.open()).toBe(false);
    done('library.browse');
    expect(browse.open()).toBe(true);
  });

  it('shows and leaves the list in turn with the key showing it', () => {
    done('general.library');
    expect(browse.open()).toBe(true);
    done('general.library');
    expect(browse.open()).toBe(false);
  });

  it('brings the library up, not the list, for the lists and the search', () => {
    done('library.list.next');
    expect(libraryUp()).toBe(true);
    expect(browse.open()).toBe(false);
    done('library.load1');
    expect(libraryUp()).toBe(false);
  });

  it('brings the library up when the knob goes over its lists', () => {
    TestBed.inject(LibraryService).view.set({ focus: 'lists' } as LibraryView);
    done('library.browse');
    expect(libraryUp()).toBe(true);
    expect(browse.open()).toBe(false);
  });

  it('shows and leaves the library in turn with the key showing it, over a list', () => {
    done('library.lists');
    done('general.library');
    expect(libraryUp()).toBe(false);
  });

  it('leaves the list under the library while it is up', () => {
    done('library.lists');
    done('library.browse');
    expect(libraryUp()).toBe(true);
    expect(browse.open()).toBe(false);
  });

  it('closes the palette over what the knob brings up', () => {
    navigation.palette.set(true);
    done('library.browse');
    expect(navigation.palette()).toBe(false);
  });

  it('opens the library, the settings and the search from the menu', () => {
    touch('button.menu');
    const entries = () => element().querySelectorAll<HTMLElement>('app-phone-menu .entry');
    expect(entries().length).toBe(3);
    entries()[0].click();
    fixture.detectChanges();
    expect(libraryUp()).toBe(true);

    navigation.libraryWanted.set({ sight: 'done' });
    fixture.detectChanges();
    touch('button.menu');
    entries()[1].click();
    fixture.detectChanges();
    expect(settingsUp()).toBe(true);

    touch('button.menu');
    entries()[2].click();
    fixture.detectChanges();
    expect(navigation.palette()).toBe(true);
  });

  it('shows a page of the settings asked for from elsewhere, and leaves with it', () => {
    navigation.openSettings('library');
    fixture.detectChanges();
    expect(settingsUp()).toBe(true);
    navigation.closeSettings();
    fixture.detectChanges();
    expect(settingsUp()).toBe(true);
    touch('section[aria-label="Settings"] .grip');
    vi.runAllTimers();
    fixture.detectChanges();
    expect(settingsUp()).toBe(false);
    expect(navigation.settings()).toBeNull();
  });

  it('offers the layers of decks with four decks only', () => {
    const layers = () => element().querySelectorAll<HTMLElement>('.layers button');
    expect(layers().length).toBe(0);

    TestBed.inject(EngineService).status.set({
      decks: [{}, {}, {}, {}],
    } as unknown as EngineStatus);
    fixture.detectChanges();
    expect(layers().length).toBe(2);
    expect([...layers()].map((l) => l.textContent?.trim())).toEqual(['A B', 'C D']);
    expect(layers()[0].getAttribute('aria-checked')).toBe('true');

    layers()[1].click();
    fixture.detectChanges();
    expect(TestBed.inject(LayerService).decks()).toEqual([2, 3]);
    expect(layers()[1].getAttribute('aria-checked')).toBe('true');
  });
});

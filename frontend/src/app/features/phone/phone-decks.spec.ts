import { Component, signal } from '@angular/core';
import { ComponentFixture, TestBed } from '@angular/core/testing';
import { LayerService } from '../../core/services/layer.service';
import { PhoneBrowse } from './phone-browse';

@Component({ selector: 'app-phone-deck', template: '', inputs: ['deck', 'right', 'compact'] })
class Deck {}

@Component({ selector: 'app-deck-waveform', template: '', inputs: ['deck', 'part'] })
class Wave {}

@Component({ selector: 'app-setting-moved', template: '' })
class Moved {}

@Component({ selector: 'app-phone-library', template: '' })
class Library {}

describe('PhoneDecks', () => {
  let fixture: ComponentFixture<unknown>;
  let browse: PhoneBrowse;
  const decks = signal([0, 1]);
  /** The phone is held sideways. */
  let sideways = false;
  afterEach(() => {
    vi.unstubAllGlobals();
    sideways = false;
  });

  async function setUp() {
    // the canvases' sizes are watched from the module's load, which the test runner cannot do
    vi.stubGlobal(
      'ResizeObserver',
      class {
        observe() {}
        unobserve() {}
        disconnect() {}
      },
    );
    vi.stubGlobal('matchMedia', () => ({
      matches: sideways,
      addEventListener() {},
      removeEventListener() {},
    }));
    const { PhoneDecks } = await import('./phone-decks');
    const { PhoneDeck } = await import('./phone-deck');
    const { PhoneLibrary } = await import('./phone-library');
    const { DeckWaveform } = await import('../deck/deck-waveform/deck-waveform');
    const { SettingMoved } = await import('../../shared/setting-moved/setting-moved');
    TestBed.overrideComponent(PhoneDecks, {
      remove: { imports: [PhoneDeck, PhoneLibrary, DeckWaveform, SettingMoved] },
      add: { imports: [Deck, Library, Wave, Moved] },
    });
    TestBed.configureTestingModule({
      providers: [PhoneBrowse, { provide: LayerService, useValue: { decks } }],
    });
    decks.set([0, 1]);
    fixture = TestBed.createComponent(PhoneDecks);
    browse = TestBed.inject(PhoneBrowse);
    fixture.detectChanges();
  }
  beforeEach(setUp);

  const element = () => fixture.nativeElement as HTMLElement;
  const handle = () => element().querySelector<HTMLButtonElement>('button.handle')!;
  const pointer = (type: 'pointerdown' | 'pointerup', clientY: number) => {
    handle().dispatchEvent(new MouseEvent(type, { clientY, bubbles: true }));
  };
  /** A finger from `from` to `to` on the handle, then the click that follows it. */
  const drag = (from: number, to: number) => {
    pointer('pointerdown', from);
    pointer('pointerup', to);
    handle().click();
    fixture.detectChanges();
  };

  it('shows the decks side by side, the waves between them', () => {
    expect(element().querySelectorAll('app-phone-deck').length).toBe(2);
    expect(element().querySelectorAll('.waves app-deck-waveform').length).toBe(4);
  });

  it('shows nothing until the backend tells two decks', () => {
    decks.set([]);
    fixture.detectChanges();
    expect(element().querySelector('app-phone-deck')).toBeNull();
  });

  it('takes the list up and away with a touch on its handle', () => {
    drag(100, 102);
    expect(browse.open()).toBe(true);
    expect(handle().getAttribute('aria-expanded')).toBe('true');
    drag(100, 98);
    expect(browse.open()).toBe(false);
  });

  it('pulls the list up or down, a click after the pull changing nothing more', () => {
    drag(200, 120);
    expect(browse.open()).toBe(true);
    drag(200, 120);
    expect(browse.open()).toBe(true);
    drag(120, 200);
    expect(browse.open()).toBe(false);
    drag(120, 200);
    expect(browse.open()).toBe(false);
  });

  it('keeps the list under the figures upright, for good', () => {
    expect(element().querySelector('app-phone-library')).not.toBeNull();
  });

  it('shows the list sideways only while the knob goes through it', async () => {
    TestBed.resetTestingModule();
    sideways = true;
    await setUp();
    expect(element().querySelector('app-phone-library')).toBeNull();
    browse.show();
    fixture.detectChanges();
    expect(element().querySelector('app-phone-library')).not.toBeNull();
  });

  it('leaves the library to a sheet that covers it', () => {
    fixture.componentRef.setInput('covered', true);
    fixture.detectChanges();
    expect(element().querySelector('app-phone-library')).toBeNull();
  });
});

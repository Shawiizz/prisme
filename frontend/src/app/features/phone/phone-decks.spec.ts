import { Component, signal } from '@angular/core';
import { ComponentFixture, TestBed } from '@angular/core/testing';
import { LayerService } from '../../core/services/layer.service';
import { IDLE_MS, PhoneBrowse } from './phone-browse';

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
  let resized = () => {};
  let SLIDE_MS = 0;
  afterEach(() => {
    vi.restoreAllMocks();
    vi.useRealTimers();
    vi.unstubAllGlobals();
    sideways = false;
  });

  async function setUp() {
    // the canvases' sizes are watched from the module's load, which the test runner cannot do
    vi.stubGlobal(
      'ResizeObserver',
      class {
        constructor(told: () => void) {
          resized = told;
        }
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
    const { PhoneDecks, SLIDE_MS: slide } = await import('./phone-decks');
    SLIDE_MS = slide;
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
    HTMLElement.prototype.setPointerCapture ??= () => {};
    decks.set([0, 1]);
    fixture = TestBed.createComponent(PhoneDecks);
    browse = TestBed.inject(PhoneBrowse);
    fixture.detectChanges();
  }
  beforeEach(setUp);

  const element = () => fixture.nativeElement as HTMLElement;
  const handle = () => element().querySelector<HTMLButtonElement>('button.handle')!;
  /** A finger on the handle at `y`, `at` ms after the page came. */
  const pointer = (type: string, y: number, at: number) => {
    const event = new MouseEvent(type, { clientY: y, bubbles: true });
    Object.defineProperty(event, 'timeStamp', { value: at });
    handle().dispatchEvent(event);
  };
  /** A finger that goes from the first of `path` to the last, `ms` between two, then lifts, and
   * the click that follows it. */
  const drag = (path: number[], ms = 100) => {
    pointer('pointerdown', path[0], 0);
    path.slice(1).forEach((y, i) => pointer('pointermove', y, (i + 1) * ms));
    pointer('pointerup', path[path.length - 1], path.length * ms);
    handle().click();
    fixture.detectChanges();
  };
  /** The list has 200 px to go. */
  const measured = () => {
    const heights: Record<string, number> = { stage: 244, lane: 22, decks: 40, lines: 40 };
    vi.spyOn(HTMLElement.prototype, 'offsetHeight', 'get').mockImplementation(function (
      this: HTMLElement,
    ) {
      return heights[this.classList[0]] ?? 0;
    });
    resized();
    fixture.detectChanges();
  };
  const far = () =>
    element().querySelector<HTMLElement>('.tracks')!.style.getPropertyValue('--pulled');

  it('shows the decks side by side, the waves between them', () => {
    expect(element().querySelectorAll('.full app-phone-deck').length).toBe(2);
    expect(element().querySelectorAll('.waves app-deck-waveform').length).toBe(4);
  });

  it('shows nothing until the backend tells two decks', () => {
    decks.set([]);
    fixture.detectChanges();
    expect(element().querySelector('app-phone-deck')).toBeNull();
  });

  it('takes the list up and away with a touch on its handle', () => {
    drag([100, 102]);
    expect(browse.open()).toBe(true);
    expect(handle().getAttribute('aria-expanded')).toBe('true');
    expect(far()).toBe('1');
    drag([100, 98]);
    expect(browse.open()).toBe(false);
    expect(far()).toBe('0');
  });

  it('follows the finger that pulls it', () => {
    measured();
    pointer('pointerdown', 300, 0);
    pointer('pointermove', 294, 100);
    pointer('pointermove', 244, 200);
    expect(far()).toBe('0.25');
    pointer('pointermove', 20, 300);
    expect(far()).toBe('1');
    pointer('pointermove', 194, 400);
    expect(far()).toBe('0.5');
    expect(browse.open()).toBe(false);
  });

  it('goes to the nearest end once let go, a click after the pull changing nothing more', () => {
    measured();
    drag([300, 290, 200]);
    expect(browse.open()).toBe(false);
    expect(far()).toBe('0');
    drag([300, 290, 180]);
    expect(browse.open()).toBe(true);
    expect(far()).toBe('1');
    drag([100, 110, 200]);
    expect(browse.open()).toBe(true);
    drag([100, 110, 220]);
    expect(browse.open()).toBe(false);
  });

  it('goes the way it is thrown, however little it was pulled', () => {
    measured();
    drag([300, 290, 270], 10);
    expect(browse.open()).toBe(true);
    drag([100, 110, 130], 10);
    expect(browse.open()).toBe(false);
  });

  it('stays up once pulled up, as long as the finger wants', () => {
    vi.useFakeTimers();
    measured();
    drag([300, 290, 100]);
    vi.advanceTimersByTime(IDLE_MS * 2);
    expect(browse.open()).toBe(true);
  });

  it('is as tall as it can be from the moment it moves until it is down again', () => {
    vi.useFakeTimers();
    const raised = () => element().classList.contains('raised');
    browse.show();
    fixture.detectChanges();
    expect(raised()).toBe(true);
    browse.hide();
    fixture.detectChanges();
    expect(raised()).toBe(true);
    vi.advanceTimersByTime(SLIDE_MS);
    fixture.detectChanges();
    expect(raised()).toBe(false);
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

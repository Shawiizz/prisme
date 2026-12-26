import { TestBed } from '@angular/core/testing';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { EngineService } from '../../../core/services/engine.service';
import { tellPreferences } from '../../../core/services/preferences.service';
import type {
  Cue,
  DeckSettings,
  EngineStatus,
  Preferences,
  TrackInfo,
} from '../../../core/models/backend';

describe('DeckWaveform', () => {
  /** What the canvases' observer, made once as the module loads, is told of their sizes. */
  let resized: (entries: unknown[]) => void = () => undefined;

  beforeEach(() => {
    vi.stubGlobal('matchMedia', () => ({ matches: false }));
    vi.stubGlobal(
      'ResizeObserver',
      class {
        constructor(told: (entries: unknown[]) => void) {
          resized = told;
        }
        observe() {}
        unobserve() {}
        disconnect() {}
      },
    );
  });

  afterEach(() => {
    clearMocks();
    vi.restoreAllMocks();
    vi.unstubAllGlobals();
  });

  /** The waveform of deck 0 with a track on decks 0 and 1, which can move or are held in place
   * by their records, the hands sent as `deck at` and the seeks as `deck seek at`. */
  async function shown(canMove = true, cues: Cue[] = []) {
    const { DeckWaveform } = await import('./deck-waveform');
    mockIPC(() => undefined);
    tellPreferences({ ui: { waveformZoom: 0 } } as Preferences);
    const engine = TestBed.inject(EngineService);
    const hands: string[] = [];
    engine.status.set({ decks: [0, 1].map(() => ({ canMove })) } as unknown as EngineStatus);
    vi.spyOn(engine, 'seek').mockImplementation(
      async (deck, at) => hands.push(`${deck} seek ${at}`) > 0,
    );
    vi.spyOn(engine, 'hand').mockImplementation(
      async (deck, at) => hands.push(`${deck} ${at}`) > 0,
    );
    const track = { path: '/a.mp3', durationS: 60, separation: 'none', cues } as TrackInfo;
    engine.tracks.set([track, track]);
    engine.decks.set(
      [0, 1].map(() => ({ passthrough: false, vinylEnabled: false }) as DeckSettings),
    );
    const fixture = TestBed.createComponent(DeckWaveform);
    fixture.componentRef.setInput('deck', 0);
    fixture.detectChanges();
    return { fixture, hands };
  }

  /** The waveform of deck 0, its overview pressed. */
  async function pressed() {
    Element.prototype.setPointerCapture = () => undefined;
    const { fixture, hands } = await shown();
    const overview = (fixture.nativeElement as HTMLElement).querySelector('.overview')!;
    overview.dispatchEvent(new PointerEvent('pointerdown', { pointerId: 1, button: 0 }));
    expect(hands.length).toBe(2);
    return { fixture, hands };
  }

  it('asks the place pressed alone, and takes no hand, on a track its record holds', async () => {
    Element.prototype.setPointerCapture = () => undefined;
    const { fixture, hands } = await shown(false);
    const element = fixture.nativeElement as HTMLElement;
    for (const view of ['.overview', '.zoom']) {
      const press = new PointerEvent('pointerdown', { pointerId: 1, button: 0 });
      element.querySelector(view)!.dispatchEvent(press);
    }
    fixture.destroy();
    expect(hands.length).toBe(2);
    expect(hands.every((h) => h.startsWith('0 seek'))).toBe(true);
  });

  /** The scrolling view of deck 0, 1000 px wide and 100 high, its track stopped at 30 s: it
   * shows 25 s to 35 s. */
  async function zoomed(cues: Cue[], loop: { startS: number; endS: number } | null = null) {
    Element.prototype.setPointerCapture = () => undefined;
    const { fixture, hands } = await shown(true, cues);
    const engine = TestBed.inject(EngineService);
    const looping = { active: true, loopInS: null, ...(loop ?? { startS: null, endS: null }) };
    engine.status.set({
      decks: [0, 1].map(() => ({ canMove: true, playing: false, rate: 1, looping })),
    } as unknown as EngineStatus);
    engine.showHeld(0, 30);
    const zoom = (fixture.nativeElement as HTMLElement).querySelector<HTMLElement>('.zoom')!;
    zoom.getBoundingClientRect = () => ({ left: 0, top: 0, width: 1000, height: 100 }) as DOMRect;
    const at = (type: string, x: number, y: number) =>
      zoom.dispatchEvent(
        new PointerEvent(type, { pointerId: 1, button: 0, clientX: x, clientY: y }),
      );
    return { engine, hands, at };
  }

  const HOT_3: Cue = { slot: { hot: 2 }, positionS: 30, loopLengthS: null, color: 0, label: '' };

  it('moves a cue taken by its flag, put where it is let go, and holds no hand', async () => {
    const { engine, hands, at } = await zoomed([HOT_3]);
    const drag = vi.spyOn(engine, 'dragCue').mockImplementation(async () => true);
    at('pointerdown', 505, 6);
    at('pointermove', 600, 6);
    at('pointerup', 600, 6);
    expect(drag).toHaveBeenCalledWith(0, { hot: 2 }, 31);
    expect(hands).toEqual([]);
  });

  it('leaves a cue where it was when its flag is pressed without sliding it', async () => {
    const { engine, at } = await zoomed([HOT_3]);
    const drag = vi.spyOn(engine, 'dragCue').mockImplementation(async () => true);
    at('pointerdown', 505, 6);
    at('pointermove', 507, 7);
    at('pointerup', 507, 7);
    expect(drag).not.toHaveBeenCalled();
  });

  it('takes a mark by its flag at the foot, inside its part', async () => {
    const outro: Cue = { ...HOT_3, slot: { mark: 'outroEnd' } };
    const { engine, at } = await zoomed([outro]);
    const drag = vi.spyOn(engine, 'dragCue').mockImplementation(async () => true);
    at('pointerdown', 505, 95);
    at('pointerup', 505, 95);
    at('pointerdown', 480, 95);
    at('pointermove', 400, 95);
    at('pointerup', 400, 95);
    expect(drag).toHaveBeenCalledTimes(1);
    expect(drag).toHaveBeenCalledWith(0, { mark: 'outroEnd' }, 29);
  });

  it('moves an edge of the loop taken by its tab', async () => {
    const { engine, at } = await zoomed([], { startS: 28, endS: 32 });
    const drag = vi.spyOn(engine, 'dragLoopEdge').mockImplementation(async () => true);
    at('pointerdown', 697, 20);
    at('pointermove', 750, 20);
    at('pointerup', 750, 20);
    expect(drag).toHaveBeenCalledWith(0, 'out', 32.5);
  });

  it('jumps where the overview is pressed, but not on a deck playing in SYNC', async () => {
    Element.prototype.setPointerCapture = () => undefined;
    const { fixture, hands } = await shown();
    const engine = TestBed.inject(EngineService);
    const overview = (fixture.nativeElement as HTMLElement).querySelector('.overview')!;
    const press = () => {
      overview.dispatchEvent(new PointerEvent('pointerdown', { pointerId: 1, button: 0 }));
      overview.dispatchEvent(new PointerEvent('pointerup', { pointerId: 1 }));
    };
    const deck = (playing: boolean, state: string) =>
      engine.status.set({
        decks: [0, 1].map(() => ({ canMove: true, playing, sync: { state } })),
      } as unknown as EngineStatus);
    deck(true, 'locked');
    press();
    expect(hands).toEqual([]);
    deck(false, 'locked');
    press();
    expect(hands.length).toBeGreaterThan(0);
    hands.length = 0;
    deck(true, 'off');
    press();
    expect(hands.length).toBeGreaterThan(0);
  });

  it('slides the edge of the jog, but not on a deck SYNC locks to the leader', async () => {
    Element.prototype.setPointerCapture = () => undefined;
    const { fixture } = await shown();
    const engine = TestBed.inject(EngineService);
    const jog = vi.spyOn(engine, 'jog').mockImplementation(async () => true);
    const zoom = (fixture.nativeElement as HTMLElement).querySelector('.zoom')!;
    const slide = () => {
      zoom.dispatchEvent(
        new PointerEvent('pointerdown', { pointerId: 1, button: 0, clientX: 100 }),
      );
      zoom.dispatchEvent(new PointerEvent('pointermove', { pointerId: 1, clientX: 140 }));
      zoom.dispatchEvent(new PointerEvent('pointerup', { pointerId: 1, clientX: 140 }));
    };
    const synced = (state: string) =>
      engine.status.set({
        decks: [0, 1].map(() => ({ canMove: true, sync: { state } })),
      } as unknown as EngineStatus);
    synced('locked');
    slide();
    expect(jog).not.toHaveBeenCalled();
    synced('off');
    slide();
    expect(jog).toHaveBeenCalled();
  });

  it('takes the hand off the record when it goes, a press still held', async () => {
    const { fixture, hands } = await pressed();
    fixture.destroy();
    expect(hands.at(-1)).toBe('0 null');
  });

  it('takes the hand off the record pressed when it shows another deck', async () => {
    const { fixture, hands } = await pressed();
    fixture.componentRef.setInput('deck', 1);
    fixture.detectChanges();
    expect(hands.at(-1)).toBe('0 null');
  });

  it('draws a deck at rest again once shown after being hidden', async () => {
    const { WaveformPainter } = await import('./waveform-painter');
    const drawn = vi.spyOn(WaveformPainter.prototype, 'drawZoomed').mockImplementation(() => {});
    vi.spyOn(WaveformPainter.prototype, 'drawOverview').mockImplementation(() => {});
    vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue({
      clearRect() {},
    } as unknown as CanvasRenderingContext2D);
    const { fixture } = await shown();
    await fixture.whenStable();
    const canvases = [...(fixture.nativeElement as HTMLElement).querySelectorAll('canvas')];
    const sized = (width: number, height: number) =>
      resized(
        canvases.map((target) => ({
          target,
          devicePixelContentBoxSize: [{ inlineSize: width, blockSize: height }],
        })),
      );
    sized(800, 100);
    const before = drawn.mock.calls.length;
    sized(800, 100);
    expect(drawn.mock.calls.length).toBe(before);
    sized(0, 0);
    sized(800, 100);
    expect(drawn.mock.calls.length).toBe(before + 1);
  });
});

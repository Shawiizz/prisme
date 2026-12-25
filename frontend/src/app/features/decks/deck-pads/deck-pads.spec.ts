import { TestBed } from '@angular/core/testing';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { EngineService } from '../../../core/services/engine.service';
import { DeckPadsStateService } from '../../../core/services/deck-pads-state.service';
import { PadKeysService } from '../../../core/services/pad-keys.service';
import { DeckPads } from './deck-pads';
import type {
  Cue,
  DeckSettings,
  EngineStatus,
  PadName,
  PadPage,
  PageLights,
  TrackInfo,
} from '../../../core/models/backend';

describe('DeckPads', () => {
  let calls: string[];

  const pad = (action: string, name: string, caption: string): PadName => ({
    action,
    name,
    caption,
    label: { key: action },
  });
  const pages: { page: PadPage; pads: PadName[] }[] = [
    { page: 'loops', pads: [pad('loop.0.25', 'LOOP', '1/4'), pad('loop.0.5', 'LOOP', '1/2')] },
    { page: 'roll', pads: [pad('roll1', 'ROLL', '1/16'), pad('roll2', 'ROLL', '1/8')] },
    {
      page: 'fx',
      pads: Array.from({ length: 32 }, (_, n) => pad(`padfx${n + 1}`, `FX ${n + 1}`, '1/2')),
    },
  ];
  const cue = (hot: number, positionS: number, color = 0xff5442): Cue => ({
    slot: { hot },
    positionS,
    loopLengthS: null,
    color,
    label: '',
  });

  beforeEach(() => {
    mockIPC((command) => (command === 'pad_pages' ? pages : undefined));
    Element.prototype.setPointerCapture = () => undefined;
    calls = [];
    const keys = TestBed.inject(PadKeysService);
    vi.spyOn(keys, 'pad').mockImplementation(
      async (d, action, held) => calls.push(`${action} ${d} ${held}`) > 0,
    );
    vi.spyOn(keys, 'pressHotCue').mockImplementation(
      async (d, slot) => calls.push(`cue ${d} ${slot}`) > 0,
    );
    vi.spyOn(keys, 'deleteHotCue').mockImplementation(
      async (d, slot) => calls.push(`delete ${d} ${slot}`) > 0,
    );
    vi.spyOn(keys, 'chooseSample').mockImplementation(async (d, slot) => {
      calls.push(`choose ${d} ${slot}`);
    });
    vi.spyOn(keys, 'triggerSample').mockImplementation(
      async (d, slot) => calls.push(`play ${d} ${slot}`) > 0,
    );
    vi.spyOn(keys, 'clearSample').mockImplementation(
      async (d, slot) => calls.push(`clear ${d} ${slot}`) > 0,
    );
    vi.spyOn(keys, 'takeSampleOff').mockImplementation(
      async (d, slot) => calls.push(`take off ${d} ${slot}`) > 0,
    );
    const engine = TestBed.inject(EngineService);
    engine.decks.set(
      [0, 1].map(
        () =>
          ({
            samples: [null, 'kick.wav'],
          }) as unknown as DeckSettings,
      ),
    );
    engine.tracks.set([
      { cues: [cue(0, 18), cue(2, 90.4, 0x3fd3b5)] } as TrackInfo,
      { cues: [] } as unknown as TrackInfo,
    ]);
    status({});
  });

  afterEach(() => {
    clearMocks();
    vi.restoreAllMocks();
  });

  function status(deck: {
    canMove?: boolean;
    samplesPlaying?: number;
    pads?: PageLights;
    fx?: PageLights;
  }) {
    const none = { lit: 0, marked: 0 };
    TestBed.inject(EngineService).status.set({
      decks: [0, 1].map(() => ({
        loaded: true,
        canMove: deck.canMove ?? true,
        samplesPlaying: deck.samplesPlaying ?? 0,
        lights: {
          cue: 'off',
          pads: { loops: deck.pads ?? none, roll: none, fx: deck.fx ?? none },
        },
      })),
    } as unknown as EngineStatus);
  }

  async function pads(deck = 0) {
    await TestBed.inject(PadKeysService).loadPages();
    const fixture = TestBed.createComponent(DeckPads);
    fixture.componentRef.setInput('deck', deck);
    fixture.detectChanges();
    const element = fixture.nativeElement as HTMLElement;
    const pointer = (type: string, target: Element, shiftKey = false, pointerId = 1) =>
      target.dispatchEvent(
        new PointerEvent(type, { pointerId, button: 0, shiftKey, bubbles: true }),
      );
    const rows = () => [...element.querySelectorAll<HTMLButtonElement>('.pad')];
    const mode = (key: string) => {
      [...element.querySelectorAll<HTMLButtonElement>('.modes button')]
        .find((b) => b.textContent?.trim() === key)!
        .click();
      fixture.detectChanges();
    };
    const text = (row: Element) =>
      [...row.querySelectorAll('.name, small')].map((e) => e.textContent);
    return { fixture, element, pointer, rows, mode, text };
  }

  it('shows the eight modes in a rail, the hot cues chosen', async () => {
    const { element, mode } = await pads();
    const keys = () => [...element.querySelectorAll<HTMLButtonElement>('.modes button')];
    expect(keys().map((k) => k.textContent!.trim())).toEqual([
      'CUE',
      'LOOP',
      'ROLL',
      'JUMP',
      'SLICE',
      'CUT',
      'FX',
      'SMPL',
    ]);
    expect(keys().map((k) => k.getAttribute('aria-pressed'))).toEqual([
      'true',
      ...Array(7).fill('false'),
    ]);
    mode('ROLL');
    expect(keys()[2].getAttribute('aria-pressed')).toBe('true');
    expect(keys()[0].getAttribute('aria-pressed')).toBe('false');
    expect(element.querySelector('.mode')!.textContent).toBe('Rolls');
  });

  it('lists the hot cues with their number, time and colour, the empty ones dashed', async () => {
    const { rows, text } = await pads();
    expect(rows()).toHaveLength(8);
    expect(text(rows()[0])).toEqual(['1', '0:18']);
    expect(text(rows()[2])).toEqual(['3', '1:30']);
    expect(rows()[0].classList.contains('is-set')).toBe(true);
    expect(rows()[0].style.getPropertyValue('--c')).toBe('#ff5442');
    expect(rows()[2].style.getPropertyValue('--c')).toBe('#3fd3b5');
    expect(rows()[1].classList.contains('is-set')).toBe(false);
    expect(text(rows()[1])).toEqual(['2', '']);
  });

  it('turns to the second page of hot cues, which another mode has not', async () => {
    const { fixture, element, rows, mode, text } = await pads();
    const keys = () => [...element.querySelectorAll<HTMLButtonElement>('.pages button')];
    expect(keys().map((k) => k.textContent!.trim())).toEqual(['1', '2']);
    keys()[1].click();
    fixture.detectChanges();
    expect(text(rows()[0])).toEqual(['9', '']);
    expect(keys()[1].getAttribute('aria-pressed')).toBe('true');
    mode('LOOP');
    expect(keys()).toHaveLength(0);
    expect(text(rows()[0])).toEqual(['LOOP', '1/4']);
    mode('CUE');
    expect(text(rows()[0])).toEqual(['1', '0:18']);
  });

  it('sets, jumps to or deletes a hot cue by its pad, shift-click or right click', async () => {
    const { rows, pointer } = await pads();
    pointer('pointerdown', rows()[2]);
    pointer('pointerdown', rows()[3], true);
    rows()[4].dispatchEvent(new MouseEvent('contextmenu', { cancelable: true, bubbles: true }));
    expect(calls).toEqual(['cue 0 2', 'delete 0 3', 'delete 0 4']);
  });

  it('presses a pad from the keyboard, held and let go at once', async () => {
    const { mode, rows } = await pads();
    mode('ROLL');
    rows()[1].click();
    expect(calls).toEqual(['roll2 0 true', 'roll2 0 false']);
  });

  it('lights a pad the backend says is on, and marks one of the deck’s size', async () => {
    const { fixture, mode, rows } = await pads();
    mode('LOOP');
    status({ pads: { lit: 0b01, marked: 0b10 } });
    fixture.detectChanges();
    expect(rows().map((r) => r.classList.contains('is-lit'))).toEqual([true, false]);
    expect(rows().map((r) => r.getAttribute('aria-pressed'))).toEqual(['true', 'false']);
    expect(rows().map((r) => r.classList.contains('is-marked'))).toEqual([false, true]);
  });

  it('lets a roll go on the deck it rolls, the mode or the deck changed since', async () => {
    const { fixture, rows, pointer, mode } = await pads(0);
    mode('ROLL');
    const row = rows()[0];
    pointer('pointerdown', row);
    mode('LOOP');
    fixture.componentRef.setInput('deck', 1);
    fixture.detectChanges();
    pointer('pointerup', row);
    expect(calls).toEqual(['roll1 0 true', 'roll1 0 false']);
  });

  it('holds two pads at once, each let go by its own pointer', async () => {
    const { mode, rows, pointer } = await pads();
    mode('ROLL');
    pointer('pointerdown', rows()[0], false, 1);
    pointer('pointerdown', rows()[1], false, 2);
    pointer('lostpointercapture', rows()[1], false, 2);
    pointer('pointerup', rows()[0], false, 1);
    expect(calls).toEqual(['roll1 0 true', 'roll2 0 true', 'roll2 0 false', 'roll1 0 false']);
  });

  it('lets what is held go when the pads go', async () => {
    const { fixture, mode, rows, pointer } = await pads();
    mode('ROLL');
    pointer('pointerdown', rows()[0]);
    fixture.destroy();
    expect(calls).toEqual(['roll1 0 true', 'roll1 0 false']);
  });

  it('keeps the pads that need a track that moves off on a track its record holds', async () => {
    const { fixture, rows, mode } = await pads();
    status({ canMove: false });
    fixture.detectChanges();
    const disabled = () => rows()[0].disabled;
    expect(disabled()).toBe(false);
    mode('LOOP');
    expect(disabled()).toBe(true);
    mode('FX');
    expect(disabled()).toBe(false);
  });

  it('plays the effect of a pad while it is held, on four pages', async () => {
    const { fixture, element, rows, mode, text, pointer } = await pads(0);
    mode('FX');
    expect(text(rows()[1])).toEqual(['FX 2', '1/2']);
    const pages = [...element.querySelectorAll<HTMLButtonElement>('.pages button')];
    expect(pages).toHaveLength(4);
    pages[3].click();
    status({ fx: { lit: 2 ** 31, marked: 0 } });
    fixture.detectChanges();
    expect(rows().map((r) => r.classList.contains('is-lit'))).toEqual([
      ...Array(7).fill(false),
      true,
    ]);
    pointer('pointerdown', rows()[7]);
    pointer('pointerup', rows()[7]);
    expect(calls).toEqual(['padfx32 0 true', 'padfx32 0 false']);
  });

  it('shows the second bank of effects when a controller asks for it', async () => {
    const { fixture, rows, text } = await pads(0);
    TestBed.inject(DeckPadsStateService).choose(0, 'fx2');
    fixture.detectChanges();
    expect(text(rows()[0])).toEqual(['FX 17', '1/2']);
  });

  it('plays a sound, chooses one for an empty slot, and clears or takes one off', async () => {
    const { rows, mode, text, pointer } = await pads();
    mode('SMPL');
    expect(rows()[0].classList.contains('is-set')).toBe(false);
    expect(text(rows()[1])).toEqual(['kick.wav', '']);
    pointer('pointerdown', rows()[0]);
    pointer('pointerdown', rows()[1]);
    pointer('pointerdown', rows()[1], true);
    rows()[1].dispatchEvent(new MouseEvent('contextmenu', { cancelable: true, bubbles: true }));
    expect(calls).toEqual(['choose 0 0', 'play 0 1', 'clear 0 1', 'take off 0 1']);
  });

  it('lights the sound playing', async () => {
    const { fixture, mode, rows } = await pads();
    mode('SMPL');
    status({ samplesPlaying: 0b10 });
    fixture.detectChanges();
    expect(
      rows()
        .map((r) => r.classList.contains('is-lit'))
        .slice(0, 3),
    ).toEqual([false, true, false]);
  });

  it('names each pad for the assigning mode by the action it does', async () => {
    const { rows, mode } = await pads(0);
    const assigned = () => rows().map((r) => r.getAttribute('data-assign'));
    expect(assigned()[1]).toBe('deck1.hotcue2');
    mode('ROLL');
    expect(assigned()).toEqual(['deck1.roll1', 'deck1.roll2']);
    mode('FX');
    expect(assigned()[1]).toBe('deck1.padfx2');
    mode('SMPL');
    expect(assigned()[3]).toBe('deck1.sample4');
  });
});

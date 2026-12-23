import { ErrorHandler } from '@angular/core';
import { TestBed } from '@angular/core/testing';
import { Channel } from '@tauri-apps/api/core';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { mockBackend } from '../backend-mock';
import { ControlState, StatusChanges, Waveform } from '../models/engine';
import { EngineService } from './engine.service';
import { ToastService } from './toast.service';
import { ConfirmService } from '../../shared/confirm/confirm';
import type { Cue, DeckSettings, TrackInfo } from '../models/backend';

describe('EngineService', () => {
  let engine: EngineService;
  let calls: [string, Record<string, unknown>][];

  beforeEach(() => {
    engine = TestBed.inject(EngineService);
    calls = [];
    const sent = async (command: string, args: Record<string, unknown> = {}) => {
      calls.push([command, args]);
      return true;
    };
    vi.spyOn(engine, 'call').mockImplementation(sent);
    vi.spyOn(engine, 'ordered').mockImplementation(sent as never);
  });

  afterEach(() => vi.restoreAllMocks());

  it('has the backend perform the keys of a deck, pressed and let go', () => {
    engine.press(1, 'cue');
    engine.press(1, 'cue', false);
    engine.togglePlay(0);
    engine.setKeyLock(1, false);
    engine.setVinylEnabled(0, true);
    const performed = { confirmed: false, track: null };
    expect(calls).toEqual([
      ['perform_action', { target: 'deck2.cue', value: 1, ...performed }],
      ['perform_action', { target: 'deck2.cue', value: 0, ...performed }],
      ['perform_action', { target: 'deck1.play', value: 1, ...performed }],
      ['perform_action', { target: 'deck2.keylock.off', value: 1, ...performed }],
      ['perform_action', { target: 'deck1.vinyl.on', value: 1, ...performed }],
    ]);
  });

  describe('sent in turn', () => {
    afterEach(() => clearMocks());

    /** The calls the backend was sent, each held until it is let reach it (`reached`). */
    function held() {
      const sent: string[] = [];
      const waiting: (() => void)[] = [];
      mockBackend(async (command, args) => {
        sent.push(command === 'perform_action' ? String(args['target']) : command);
        await new Promise<void>((reached) => waiting.push(reached));
      });
      const reached = () => waiting.shift()?.();
      return { sent, reached };
    }

    it('sends each action once the one before reached the backend, its answer told apart', async () => {
      vi.restoreAllMocks();
      const { sent, reached } = held();
      const pressed = engine.press(0, 'censor');
      const released = engine.press(0, 'censor', false);
      await vi.waitFor(() => expect(sent).toEqual(['deck1.censor']));
      reached();
      await vi.waitFor(() => expect(sent).toEqual(['deck1.censor', 'deck1.censor']));
      reached();
      expect(await pressed).toBe(true);
      expect(await released).toBe(true);
    });

    it('sends a fader dragged one value at a time, the latest once the one before was performed', async () => {
      vi.restoreAllMocks();
      const sent: string[] = [];
      const waiting: (() => void)[] = [];
      mockBackend(async (command, args) => {
        sent.push(`${args['target']}=${args['value']}`);
        await new Promise<void>((performed) => waiting.push(performed));
      });
      const first = engine.move('deck1.filter', 0.1);
      void engine.move('deck1.filter', 0.2);
      void engine.move('deck1.filter', 0.3);
      const last = engine.move('deck1.filter', 0.4);
      await vi.waitFor(() => expect(sent).toEqual(['deck1.filter=0.1']));
      waiting.shift()?.();
      await vi.waitFor(() => expect(sent).toEqual(['deck1.filter=0.1', 'deck1.filter=0.4']));
      waiting.shift()?.();
      expect(await first).toBe(true);
      expect(await last).toBe(true);
      expect(sent).toHaveLength(2);
      void engine.move('deck1.filter', 0.5);
      await vi.waitFor(() => expect(sent).toHaveLength(3));
      waiting.shift()?.();
    });

    it('lets a key whose press is lost go after its press', async () => {
      vi.restoreAllMocks();
      const { sent, reached } = held();
      void engine.press(0, 'sync');
      void engine.lose(0, 'sync');
      await vi.waitFor(() => expect(sent).toEqual(['deck1.sync']));
      reached();
      await vi.waitFor(() => expect(sent).toEqual(['deck1.sync', 'let_go_key']));
      reached();
    });

    it('gives a call that never reached the backend up for lost after a while', async () => {
      vi.restoreAllMocks();
      vi.useFakeTimers();
      const sent: string[] = [];
      mockBackend((command, args) => {
        sent.push(String(args['target']));
        return args['target'] === 'deck1.censor' ? new Promise(() => undefined) : undefined;
      });
      void engine.press(0, 'censor');
      const next = engine.press(0, 'cue');
      await vi.advanceTimersByTimeAsync(1000);
      expect(sent).toEqual(['deck1.censor']);
      await vi.advanceTimersByTimeAsync(1000);
      expect(sent).toEqual(['deck1.censor', 'deck1.cue']);
      expect(await next).toBe(true);
      vi.useRealTimers();
    });

    it('goes on after a call that failed, which is said', async () => {
      vi.restoreAllMocks();
      mockBackend((command, args) => {
        if (args['target'] === 'deck1.play') throw { code: 'other', message: 'no deck' };
      });
      expect(await engine.press(0, 'play')).toBe(false);
      expect(engine.error()).toBe('no deck');
      expect(await engine.press(0, 'cue')).toBe(true);
    });
  });

  describe('a deck that plays', () => {
    afterEach(() => clearMocks());

    const refused = (eject: boolean) => ({
      code: 'deckPlays',
      deck: 0,
      eject,
    });

    const toasts = () => TestBed.inject(ToastService).shown();

    it('says in a toast, and not as an error, that it keeps its track', async () => {
      expect(await engine.failed(refused(false))).toBe(false);
      expect(toasts()).toEqual([
        expect.objectContaining({
          text: 'Deck A is playing: nothing is loaded on it',
          kind: 'refusal',
        }),
      ]);
      expect(engine.error()).toBeNull();
    });

    it('says in a toast that a record holds its deck in place', async () => {
      const held = {
        code: 'recordHolds',
        deck: 1,
      };
      expect(await engine.failed(held)).toBe(false);
      expect(toasts().map((t) => t.text)).toEqual(['The record holds deck B in ABS']);
      expect(engine.error()).toBeNull();
    });

    it('gives its track up once the DJ says so, the action asked again', async () => {
      const confirm = vi.spyOn(TestBed.inject(ConfirmService), 'ask');
      const asked = {
        code: 'confirmReplace',
        target: 'deck2.eject',
        deck: 1,
        eject: true,
        track: null,
      };
      confirm.mockResolvedValueOnce(false);
      expect(await engine.failed(asked)).toBe(false);
      expect(calls).toEqual([]);
      confirm.mockResolvedValueOnce(true);
      expect(await engine.failed(asked)).toBe(true);
      expect(calls).toEqual([
        [
          'perform_action',
          {
            target: 'deck2.eject',
            value: 1,
            confirmed: true,
            track: null,
          },
        ],
      ]);
    });

    it('shows the keys of a controller answering it, by their names if their profile gives them', async () => {
      const confirm = vi.spyOn(TestBed.inject(ConfirmService), 'ask').mockResolvedValue(false);
      const asked = {
        code: 'confirmReplace',
        target: 'library.load1',
        deck: 0,
        eject: false,
        track: '/music/a.flac',
      };
      await engine.failed(asked, undefined, () => ({ yes: 'STORE', no: 'ERASE' }));
      expect(confirm).toHaveBeenLastCalledWith(
        expect.objectContaining({ action: 'library.load1', keys: 'STORE: Load · ERASE: Cancel' }),
      );
      await engine.failed(asked, undefined, () => ({}));
      expect(confirm).toHaveBeenLastCalledWith(expect.objectContaining({ keys: 'Same key: Load' }));
      await engine.failed(asked);
      expect(confirm.mock.lastCall?.[0]).not.toHaveProperty('keys');
    });

    it('loads the track the DJ was asked about once the DJ says so', async () => {
      vi.spyOn(TestBed.inject(ConfirmService), 'ask').mockResolvedValueOnce(true);
      const asked = {
        code: 'confirmReplace',
        target: 'library.load1.play',
        deck: 0,
        eject: false,
        track: '/music/a.flac',
      };
      expect(await engine.failed(asked)).toBe(true);
      expect(calls).toEqual([
        [
          'perform_action',
          {
            target: 'library.load1.play',
            value: 1,
            confirmed: true,
            track: '/music/a.flac',
          },
        ],
      ]);
    });
  });

  describe('a deck put on its record while nothing comes into it', () => {
    afterEach(() => clearMocks());

    const nothing = (target: string | null) => ({
      code: 'confirmInput',
      deck: 1,
      device: 'UMC404HD',
      target,
    });

    it('asks to plug a card in, the action of a controller performed again once the DJ says so', async () => {
      const confirm = vi.spyOn(TestBed.inject(ConfirmService), 'ask');
      confirm.mockResolvedValueOnce(false);
      expect(await engine.failed(nothing('deck2.vinyl.on'))).toBe(false);
      expect(calls).toEqual([]);
      expect(engine.error()).toBeNull();
      confirm.mockResolvedValueOnce(true);
      expect(await engine.failed(nothing('deck2.vinyl.on'))).toBe(true);
      expect(confirm).toHaveBeenLastCalledWith(
        expect.objectContaining({
          title: 'Plug UMC404HD into the decks?',
          detail: expect.stringContaining('Nothing comes into deck B'),
        }),
      );
      expect(calls).toEqual([
        [
          'perform_action',
          {
            target: 'deck2.vinyl.on',
            value: 1,
            confirmed: true,
            track: null,
          },
        ],
      ]);
    });

    it('chooses the mode of the deck again once the DJ says so', async () => {
      vi.mocked(engine.call).mockRestore();
      const asked: unknown[] = [];
      mockIPC((command, args) => {
        asked.push([command, args]);
        if (!(args as { confirmed: boolean }).confirmed) throw nothing(null);
      });
      vi.spyOn(TestBed.inject(ConfirmService), 'ask').mockResolvedValueOnce(true);
      expect(await engine.setDeckMode(1, 'absolute')).toBe(true);
      expect(asked).toEqual([
        ['set_deck_mode', { deck: 1, mode: 'absolute', confirmed: false }],
        ['set_deck_mode', { deck: 1, mode: 'absolute', confirmed: true }],
      ]);
    });
  });

  it('reports a state it fails to take, and listens anew, told all again', async () => {
    vi.useFakeTimers();
    const channels: Channel<StatusChanges>[] = [];
    mockIPC((command, args) => {
      if (command === 'subscribe_status') {
        channels.push((args as { channel: Channel<StatusChanges> }).channel);
      }
    });
    const reported = vi.spyOn(TestBed.inject(ErrorHandler), 'handleError');
    reported.mockImplementation(() => {});
    void engine.connect();
    await vi.advanceTimersByTimeAsync(0);
    // no decks: it cannot be taken
    channels[0].onmessage({} as StatusChanges);
    channels[0].onmessage({} as StatusChanges);
    expect(reported).toHaveBeenCalledOnce();
    await vi.advanceTimersByTimeAsync(1000);
    expect(channels).toHaveLength(2);
    clearMocks();
    vi.useRealTimers();
  });

  it('listens anew when no state comes for three seconds, and not before', async () => {
    vi.useFakeTimers();
    let subscribed = 0;
    mockIPC((command) => {
      if (command === 'subscribe_status') subscribed++;
    });
    const reported = vi.spyOn(TestBed.inject(ErrorHandler), 'handleError');
    reported.mockImplementation(() => {});
    void engine.connect();
    await vi.advanceTimersByTimeAsync(2500);
    expect(subscribed).toBe(1);
    await vi.advanceTimersByTimeAsync(1000);
    expect(reported).toHaveBeenCalledOnce();
    expect(subscribed).toBe(2);
    clearMocks();
    vi.useRealTimers();
  });

  describe('what the backend changed', () => {
    const drop: Cue = {
      slot: { hot: 2 },
      positionS: 12,
      loopLengthS: null,
      color: 0xff0000,
      label: '',
    };
    const level = { level: 1, on: true };
    const stemMix = { vocals: level, drums: level, bass: level, other: level };
    const pads = { fxFocus: null, fxShown: 0 };

    const settings = [1, 1, 1, 1].map((pitch) => ({ pitch }) as DeckSettings);

    function controls(changes: Partial<ControlState>): Partial<ControlState> {
      return {
        mixer: {} as ControlState['mixer'],
        decks: settings,
        tracks: [null, { loadId: 7, keyShift: -2, stemMix, cues: [drop] } as never, null, null],
        loading: [false, false, false, false],
        quantize: true,
        pitchRange: 0.16,
        perform: [pads, pads, pads, pads],
        preview: { track: null, opening: null },
        ...changes,
      };
    }

    beforeEach(() =>
      engine.tracks.set([null, { loadId: 7, cues: [] } as unknown as TrackInfo, null, null]),
    );

    it('takes of the mixer the fields that changed, the others kept as they were', () => {
      engine['applyControls'](controls({ mixer: { limiter: true } as never }));
      engine['applyControls']({ mixer: { talkover: true } });
      expect(engine.controls()!.mixer).toEqual({ limiter: true, talkover: true });
    });

    it('shows the decks and the tracks as the backend has them', () => {
      const decks = settings.map((d, i) => (i === 0 ? { ...d, pitch: 1.04 } : d));
      engine['applyControls'](controls({ decks }));
      expect(engine.decks()[0].pitch).toBe(1.04);
      expect(engine.tracks()[1]).toEqual(
        expect.objectContaining({ keyShift: -2, cues: [drop] }) as TrackInfo,
      );
    });

    it('leaves what did not change as it was', () => {
      engine['applyControls'](controls({}));
      const before = engine.decks();
      const track = engine.tracks()[1];
      engine['applyControls'](controls({}));
      expect(engine.decks()).toBe(before);
      expect(engine.tracks()[1]).toBe(track);
    });

    it('takes the decks that changed, the others kept as they were', () => {
      engine['applyControls'](controls({}));
      const before = engine.decks();
      const moved = { pitch: 1.02 } as DeckSettings;
      engine['applyControls']({ decks: [{ ...before[0] }, moved, before[2], before[3]] });
      expect(engine.decks()[1]).toBe(moved);
      expect(engine.decks()[0]).toBe(before[0]);
      expect(engine.controls()!.decks).toEqual(engine.decks());
    });

    it('keeps the sections the backend did not send again', () => {
      engine['applyControls'](controls({}));
      const { tracks, preview } = engine.controls()!;
      const perform: ControlState['perform'] = [pads, pads, pads, { fxFocus: 2, fxShown: 2 }];
      engine['applyControls']({ perform });
      expect(engine.controls()!.perform).toBe(perform);
      expect(engine.controls()!.tracks).toBe(tracks);
      expect(engine.controls()!.preview).toBe(preview);
      expect(engine.tracks()[1]?.keyShift).toBe(-2);
    });

    it('shows a track put on a deck whoever loaded it, and lets one taken off go', () => {
      const watched: unknown[] = [];
      mockIPC((command, args) => {
        if (command === 'watch_waveform') watched.push(args);
      });
      const loading: ControlState['loading'] = [false, true, false, false];
      engine['applyControls'](controls({ loading }));
      expect(engine.loading()).toEqual(loading);
      const loaded = { loadId: 8, deck: 1, keyShift: 0, stemMix, cues: [] } as unknown as TrackInfo;
      engine['applyControls'](controls({ tracks: [null, loaded, null, null] }));
      expect(engine.tracks()[1]).toBe(loaded);
      expect(watched).toHaveLength(1);
      engine.waveforms.set([null, {} as Waveform, null, null]);
      engine['applyControls'](controls({ tracks: [null, null, null, null] }));
      expect(engine.tracks()[1]).toBeNull();
      expect(engine.waveforms()[1]).toBeNull();
      clearMocks();
    });
  });
});

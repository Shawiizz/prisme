import { ComponentFixture, TestBed } from '@angular/core/testing';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { ControlState } from '../../../core/models/engine';
import { EngineService } from '../../../core/services/engine.service';
import { LayerService } from '../../../core/services/layer.service';
import { ConsoleMixer } from './console-mixer';
import type {
  DeckSettings,
  EngineStatus,
  FxUnit,
  KnobState,
  StemKnob,
} from '../../../core/models/backend';

const KNOB: KnobState = { at: 0.5, reads: { db: 0 }, home: 0.5 };

const ECHO = {
  kind: 'echo',
  enabled: false,
  mix: 0.4,
  amount: 0.5,
  param2: 0.5,
  beats: 0.5,
} as const;
/** The mixer's effects, on `decks`. */
const unit = (decks: FxUnit['decks'], master = false): FxUnit => ({
  slots: [ECHO, ECHO, ECHO],
  enabled: true,
  master,
  decks,
  saved: null,
});

const STEMS: StemKnob[] = [
  { part: 'vocals', level: 1, on: true, waiting: false, ready: true },
  { part: 'drums', level: 0.5, on: false, waiting: false, ready: true },
];

describe('ConsoleMixer', () => {
  afterEach(() => {
    clearMocks();
    vi.restoreAllMocks();
  });

  /** The mixer of decks 0 and 1, the software one or an external one, the backend asked for
   * what it performs, with `count` decks in use; the first deck's track is separated into
   * `stems`. */
  function shown(internal: boolean, stems: StemKnob[] = [], count = 2, channels = internal) {
    mockIPC(() => undefined);
    const engine = TestBed.inject(EngineService);
    engine.controls.set({
      routing: { internal, channels },
      mixer: {
        knobs: { crossfader: { at: 0.2, home: 0.5 }, cueMix: KNOB, headphones: KNOB },
        unit: unit([false, false, false, false]),
      },
    } as unknown as ControlState);
    engine.decks.set(
      Array.from({ length: count }, () => ({
        volume: 1,
        cue: false,
        strip: { kills: [false, false, false] },
        knobs: { trim: KNOB, filter: KNOB, eq: [KNOB, KNOB, KNOB] },
      })) as unknown as DeckSettings[],
    );
    engine.status.set({
      decks: Array.from({ length: count }, (_, deck) => ({ stems: deck === 0 ? stems : [] })),
      meters: { decks: [] },
    } as unknown as EngineStatus);
    const performed: [string, number][] = [];
    const record = async (target: string, value: number) => {
      performed.push([target, value]);
      return true;
    };
    vi.spyOn(engine, 'perform').mockImplementation(record);
    vi.spyOn(engine, 'move').mockImplementation(record);
    const fixture = TestBed.createComponent(ConsoleMixer);
    fixture.componentRef.setInput('decks', [0, 1]);
    fixture.detectChanges();
    return { fixture, performed };
  }

  it('shows the knobs a controller drives beside an external mixer, without its faders', () => {
    const { fixture } = shown(false, [], 2, true);
    expect(all(fixture, 'app-console-channel').length).toBe(2);
    expect(all(fixture, 'app-console-channel app-knob').length).toBe(10);
    expect(all(fixture, 'app-fader, .cue, .headphones').length).toBe(0);
    expect(all(shown(false).fixture, 'app-mini-mixer').length).toBe(1);
  });

  const all = (fixture: ComponentFixture<ConsoleMixer>, selector: string) =>
    Array.from((fixture.nativeElement as HTMLElement).querySelectorAll<HTMLElement>(selector));

  /** The names on the knobs of `channel`. */
  const labels = (fixture: ComponentFixture<ConsoleMixer>, channel: number) =>
    Array.from(
      all(fixture, 'app-console-channel')[channel].querySelectorAll(
        'app-knob .label .face:first-child',
      ),
    ).map((label) => label.textContent?.trim());

  const stemKey = (fixture: ComponentFixture<ConsoleMixer>, channel: number) =>
    all(fixture, 'app-console-channel')[channel].querySelectorAll<HTMLButtonElement>('.key')[1];

  it('shows a channel for each deck with its trim, EQ and filter', () => {
    const { fixture } = shown(true);
    expect(all(fixture, 'app-console-channel')).toHaveLength(2);
    expect(labels(fixture, 0)).toEqual(['TRIM', 'HIGH', 'MID', 'LOW', 'FILTER']);
  });

  it('shows what an external mixer is sent instead of the channels', () => {
    const { fixture } = shown(false);
    expect(all(fixture, 'app-console-channel')).toHaveLength(0);
    expect(all(fixture, 'app-mini-mixer')).toHaveLength(1);
  });

  it('has the backend kill a band by its name, and send a deck to the headphones', () => {
    const { fixture, performed } = shown(true);
    const channel = all(fixture, 'app-console-channel')[1];
    channel.querySelectorAll<HTMLElement>('app-knob .label')[1].click();
    channel.querySelectorAll<HTMLElement>('.key')[0].click();
    expect(performed).toEqual([
      ['deck2.eq.high.kill.toggle', 1],
      ['deck2.headphones.on', 1],
    ]);
  });

  it('sets the filter of a deck from its knob, in the stem mode too', () => {
    const { fixture, performed } = shown(true, STEMS);
    const filter = (channel: number) =>
      all(fixture, 'app-console-channel')[channel].querySelector<HTMLElement>(
        'app-knob:last-child',
      )!;
    const turn = (knob: HTMLElement) =>
      knob.querySelector('svg')!.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowUp' }));
    turn(filter(1));
    stemKey(fixture, 0).click();
    fixture.detectChanges();
    turn(filter(0));
    expect(performed).toEqual([
      ['deck2.filter', 0.52],
      ['deck1.filter', 0.52],
    ]);
  });

  it('puts the crossfader back in the middle on a double click', () => {
    const { fixture, performed } = shown(true);
    const [crossfader] = all(fixture, '.crossfader app-fader');
    crossfader.dispatchEvent(new MouseEvent('dblclick'));
    expect(performed).toEqual([['mixer.crossfader', 0.5]]);
  });

  it('mirrors the second channel, the levels of both in the middle', () => {
    const { fixture } = shown(true);
    const [first, second] = all(fixture, 'app-console-channel');
    expect(first.classList.contains('mirrored')).toBe(false);
    expect(second.classList.contains('mirrored')).toBe(true);
    expect(first.querySelector('.level canvas')).not.toBeNull();
  });

  it('offers no layer with two decks', () => {
    const { fixture } = shown(true);
    expect(all(fixture, 'app-layer-keys')).toHaveLength(0);
  });

  it('has a channel for each of four decks under its letter, A and B in the middle, and no layer', () => {
    const { fixture } = shown(true, [], 4);
    fixture.componentRef.setInput('decks', [0, 1, 2, 3]);
    fixture.detectChanges();
    expect(all(fixture, '.channel .pr-tile').map((tile) => tile.textContent)).toEqual([
      'C',
      'A',
      'B',
      'D',
    ]);
    const mirrored = all(fixture, 'app-console-channel').map((c) =>
      c.classList.contains('mirrored'),
    );
    expect(mirrored).toEqual([false, false, true, true]);
    expect(all(fixture, 'app-layer-keys')).toHaveLength(0);
  });

  it('names the layers by their decks, and chooses the one pressed', () => {
    const { fixture } = shown(true, [], 4);
    const tiles = all(fixture, 'app-layer-keys button');
    expect(tiles.map((tile) => tile.textContent?.trim())).toEqual(['A B', 'C D']);
    expect(tiles.map((tile) => tile.getAttribute('aria-pressed'))).toEqual(['true', 'false']);
    tiles[1].click();
    fixture.detectChanges();
    expect(TestBed.inject(LayerService).layer()).toBe(1);
    expect(
      all(fixture, 'app-layer-keys button').map((tile) => tile.getAttribute('aria-pressed')),
    ).toEqual(['false', 'true']);
  });

  it("shows the mixer's effects once a controller puts them on a deck, their key on them", () => {
    const { fixture, performed } = shown(true);
    expect(all(fixture, 'app-beat-fx')).toHaveLength(0);
    const engine = TestBed.inject(EngineService);
    engine.controls.update((c) => ({
      ...c!,
      mixer: { ...c!.mixer, unit: unit([false, true, false, false]) },
    }));
    fixture.detectChanges();
    const [effects] = all(fixture, 'app-beat-fx');
    const text = (selector: string) =>
      Array.from(effects.querySelectorAll(selector), (shown) => shown.textContent?.trim());
    expect([text('button'), text('.beats'), text('.place')]).toEqual([['Echo'], ['1/2'], ['B']]);
    expect(effects.querySelector<HTMLElement>('.level i')!.style.width).toBe('40%');
    effects.querySelector('button')!.click();
    expect(performed).toEqual([['unit.fx.on', 1]]);
  });

  it('cannot show stems for a track that is not separated', () => {
    const { fixture } = shown(true);
    expect(stemKey(fixture, 0).disabled).toBe(true);
    expect(stemKey(fixture, 0).title).toContain('Separate this track');
  });

  it('turns the knobs into the levels of the stems, and mutes one by its name', () => {
    const { fixture, performed } = shown(true, STEMS);
    stemKey(fixture, 0).click();
    fixture.detectChanges();
    expect(labels(fixture, 0)).toEqual(['VOCAL', 'DRUMS', 'FILTER']);
    expect(labels(fixture, 1)).toEqual(['TRIM', 'HIGH', 'MID', 'LOW', 'FILTER']);
    all(fixture, 'app-console-channel')[0]
      .querySelectorAll<HTMLElement>('app-knob .label')[1]
      .click();
    expect(performed).toEqual([['deck1.drums', 1]]);
  });
});

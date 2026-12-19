import { TestBed } from '@angular/core/testing';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { EngineService } from '../../../core/services/engine.service';
import { StemsService } from '../../../core/services/stems.service';
import type {
  DeckStatus,
  EngineStatus,
  Separation,
  StemKnob,
  TrackInfo,
} from '../../../core/models/backend';

describe('DeckStems', () => {
  beforeEach(() => {
    vi.stubGlobal(
      'ResizeObserver',
      class {
        observe() {}
        unobserve() {}
        disconnect() {}
      },
    );
    mockIPC(() => undefined);
  });
  afterEach(() => {
    clearMocks();
    vi.unstubAllGlobals();
  });

  const knob = (part: StemKnob['part'], on = true): StemKnob => ({
    part,
    level: 1,
    on,
    waiting: false,
    ready: true,
  });

  async function shown(
    separation: Separation,
    stems: StemKnob[] = [],
    track: Partial<TrackInfo> | null = { path: '/a.mp3' },
    separating: number | null = null,
  ) {
    const { DeckStems } = await import('./deck-stems');
    const engine = TestBed.inject(EngineService);
    engine.tracks.set([track && ({ separation, partial: false, ...track } as TrackInfo)]);
    engine.status.set({ decks: [{ stems, separating } as DeckStatus] } as EngineStatus);
    const fixture = TestBed.createComponent(DeckStems);
    fixture.componentRef.setInput('deck', 0);
    fixture.detectChanges();
    return { engine, element: fixture.nativeElement as HTMLElement };
  }

  it('offers to separate a track that is not, in the place of the lanes', async () => {
    const { element } = await shown('none');
    const stems = TestBed.inject(StemsService);
    const separate = vi.spyOn(stems, 'separate').mockResolvedValue(undefined as never);
    const bar = element.querySelector<HTMLButtonElement>('.separate')!;
    expect(bar.textContent).toContain('Separate this track into stems');
    expect(element.querySelector('.lanes')).toBeNull();
    expect(element.querySelector('.mute')).toBeNull();
    bar.click();
    expect(separate).toHaveBeenCalledWith(['/a.mp3']);
  });

  it('cannot separate without a track', async () => {
    const empty = await shown('none', [], null);
    expect(empty.element.querySelector<HTMLButtonElement>('.separate')!.disabled).toBe(true);
  });

  it('fills the lanes as the separation goes, with how far it is beside them, and no key', async () => {
    const { element } = await shown('full', [knob('vocals')], { path: '/a.mp3' }, 0.42);
    expect(element.querySelector('.separate')).toBeNull();
    expect(element.querySelector('.lanes')).not.toBeNull();
    expect(element.querySelector('.progress')?.textContent).toContain('42 %');
  });

  it('shows the lanes of a track not separated yet with how far its models are', async () => {
    const { element } = await shown('none', [], { path: '/a.mp3' }, 0.1);
    expect(element.querySelector('.separate')).toBeNull();
    expect(element.querySelector('.lanes')).not.toBeNull();
    expect(element.querySelector('.progress')?.textContent).toContain('10 %');
  });

  it('shows no progress once the track is separated', async () => {
    const { element } = await shown('full', [knob('vocals')]);
    expect(element.querySelector('.progress')).toBeNull();
  });

  it('gives a key per part to mute it, filled while it is muted', async () => {
    const { engine, element } = await shown('full', [
      knob('vocals'),
      knob('drums', false),
      knob('bass'),
      knob('melody'),
    ]);
    expect(element.querySelector('.lanes')).not.toBeNull();
    const keys = [...element.querySelectorAll<HTMLButtonElement>('.mute button')];
    expect(keys.map((k) => k.textContent?.trim())).toEqual(['VOCAL', 'DRUMS', 'BASS', 'MELO']);
    expect(keys.map((k) => k.getAttribute('aria-pressed'))).toEqual([
      'false',
      'true',
      'false',
      'false',
    ]);
    const press = vi.spyOn(engine, 'press').mockResolvedValue(true);
    keys[1].click();
    expect(press).toHaveBeenCalledWith(0, 'drums');
  });

  it('names the two parts of a track separated into vocals alone', async () => {
    const { element } = await shown('vocals', [knob('vocals'), knob('instrumental')]);
    const keys = [...element.querySelectorAll('.mute button')];
    expect(keys.map((k) => k.textContent?.trim())).toEqual(['VOCAL', 'INST']);
  });
});

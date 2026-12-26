import { NgTemplateOutlet } from '@angular/common';
import { Component, Directive, booleanAttribute, input, signal } from '@angular/core';
import { TestBed } from '@angular/core/testing';
import type { DecksContent } from '../../../core/models/backend';
import { TPipe } from '../../../core/i18n/t.pipe';
import { LayerService } from '../../../core/services/layer.service';
import { PreferencesService } from '../../../core/services/preferences.service';
import { ScreensService } from '../../../core/services/screens.service';
import { ViewPart, ViewService } from '../../../core/services/view.service';

@Directive({ selector: '[appDeckDropTarget]' })
class DropTargetStub {
  readonly deck = input.required<number>({ alias: 'appDeckDropTarget' });
}

@Component({ selector: 'app-deck-waveform', template: '' })
class WaveformStub {
  readonly deck = input.required<number>();
  readonly part = input('both');
}

@Component({ selector: 'app-setting-moved', template: '' })
class MovedStub {}

@Component({ selector: 'app-console-mixer', template: '' })
class MixerStub {
  readonly decks = input.required<number[]>();
}

@Component({ selector: 'app-deck-head', template: '' })
class HeadStub {
  readonly deck = input.required<number>();
}

@Component({ selector: 'app-deck-stems', template: '' })
class StemsStub {
  readonly deck = input.required<number>();
  readonly mirror = input(false, { transform: booleanAttribute });
  readonly compact = input(false, { transform: booleanAttribute });
}

@Component({ selector: 'app-deck-pads', template: '' })
class PadsStub {
  readonly deck = input.required<number>();
  readonly mirror = input(false, { transform: booleanAttribute });
  readonly compact = input(false, { transform: booleanAttribute });
}

@Component({ selector: 'app-deck-play', template: '' })
class PlayStub {
  readonly deck = input.required<number>();
  readonly mirror = input(false, { transform: booleanAttribute });
  readonly compact = input(false, { transform: booleanAttribute });
}

/** A window with room for the controls of four decks, or not. */
function sized(room: boolean) {
  vi.stubGlobal('matchMedia', () => ({
    matches: room,
    addEventListener() {},
    removeEventListener() {},
  }));
}
const small = () => sized(false);

describe('DecksScreen', () => {
  beforeEach(() => {
    localStorage.clear();
    small();
    vi.stubGlobal(
      'ResizeObserver',
      class {
        observe() {}
        unobserve() {}
        disconnect() {}
      },
    );
  });
  afterEach(() => {
    localStorage.clear();
    vi.unstubAllGlobals();
  });

  async function shown(
    apart: DecksContent | null = null,
    screen: { open: boolean; content: DecksContent } = { open: false, content: 'wavesAndDecks' },
    all = [0, 1],
  ) {
    const show = vi.fn();
    const layer = { decks: signal([0, 1]), all: signal(all), count: signal(all.length / 2), show };
    const { DecksScreen } = await import('./decks-screen');
    TestBed.overrideComponent(DecksScreen, {
      set: {
        imports: [
          DropTargetStub,
          NgTemplateOutlet,
          TPipe,
          WaveformStub,
          MovedStub,
          MixerStub,
          HeadStub,
          StemsStub,
          PadsStub,
          PlayStub,
        ],
      },
    });
    TestBed.configureTestingModule({
      providers: [
        { provide: LayerService, useValue: layer },
        { provide: ScreensService, useValue: { open: signal(screen.open) } },
        {
          provide: PreferencesService,
          useValue: { ui: signal({ decksContent: screen.content }) },
        },
      ],
    });
    const fixture = TestBed.createComponent(DecksScreen);
    fixture.componentRef.setInput('apart', apart);
    fixture.detectChanges();
    const element = fixture.nativeElement as HTMLElement;
    const count = (selector: string) => element.querySelectorAll(selector).length;
    const hide = (part: ViewPart) => {
      TestBed.inject(ViewService).toggle(part);
      fixture.detectChanges();
    };
    return { element, count, hide, show };
  }

  it('shows the two decks around the mixer, with the whole tracks, the stems and the pads', async () => {
    const { count } = await shown();
    expect(count('app-deck-head')).toBe(2);
    expect(count('.lane.over')).toBe(2);
    expect(count('app-deck-stems')).toBe(2);
    expect(count('app-deck-pads')).toBe(2);
    expect(count('app-deck-play')).toBe(2);
    expect(count('app-console-mixer')).toBe(1);
  });

  it('puts the whole tracks away, and the zooms take their room', async () => {
    const { element, count, hide } = await shown();
    hide('overviews');
    expect(count('.lane.over')).toBe(0);
    expect(count('.lane')).toBe(2);
    expect(element.querySelector('.waves')?.classList).toContain('flat');
  });

  it('stacks the waves of four decks, the letter of each bringing its controls', async () => {
    const { element, count, show } = await shown(null, undefined, [0, 1, 2, 3]);
    const letters = (selector: string) =>
      [...element.querySelectorAll(selector)].map((e) => e.textContent?.trim()).join('');
    expect(letters('.lane:not(.over) .pr-tile')).toBe('ABCD');
    expect(letters('.lane.over .pr-tile')).toBe('AB');
    expect(letters('.lane:not(.over) .pr-tile--outline')).toBe('CD');
    expect(count('app-deck-head')).toBe(2);
    element.querySelector<HTMLButtonElement>('.lane:not(.over) .pr-tile--outline')!.click();
    expect(show).toHaveBeenCalledWith(2);
  });

  it('shows the controls of the four decks where there is room, in two rows', async () => {
    sized(true);
    const { element, count } = await shown(null, undefined, [0, 1, 2, 3]);
    expect(count('app-deck-play')).toBe(4);
    expect(count('.deck.right')).toBe(2);
    expect(count('.deck.second')).toBe(2);
    expect(count('app-console-mixer')).toBe(1);
    expect(count('.lane .pr-tile--outline')).toBe(0);
    // each whole track on its deck
    expect(count('.lane.over')).toBe(0);
    expect(count('.deck .whole app-deck-waveform')).toBe(4);
    expect(element.querySelector('.console')?.classList).toContain('four');
  });

  it('puts the whole track of each of four decks under its zoom where the waves are alone', async () => {
    const { count } = await shown('waves', undefined, [0, 1, 2, 3]);
    expect(count('.lane.with-whole')).toBe(4);
    expect(count('app-deck-waveform')).toBe(8);
  });

  it('puts the stems and the pads away without touching the platters', async () => {
    const { count, hide } = await shown();
    hide('stems');
    hide('pads');
    expect(count('app-deck-stems')).toBe(0);
    expect(count('app-deck-pads')).toBe(0);
    expect(count('app-deck-play')).toBe(2);
    expect(count('.hands.no-pads')).toBe(2);
  });

  it('puts the mixer away and shares the width between the decks', async () => {
    const { element, count, hide } = await shown();
    hide('mixer');
    expect(count('app-console-mixer')).toBe(0);
    expect(count('app-deck-head')).toBe(2);
    expect(element.querySelector('.console')?.classList).toContain('no-mixer');
  });

  it('is not apart in the main window', async () => {
    const { element } = await shown();
    expect(element.classList).not.toContain('apart');
  });

  it('shows the waves and the whole console in the decks window on a screen of their own', async () => {
    const { element, count } = await shown('wavesAndDecks');
    expect(element.classList).toContain('apart');
    expect(count('app-deck-waveform')).toBe(4);
    expect(count('app-deck-head')).toBe(2);
    expect(count('app-console-mixer')).toBe(1);
  });

  it('shows the waves alone when the decks window is asked for nothing else', async () => {
    const { element, count } = await shown('waves');
    expect(element.classList).toContain('apart');
    expect(count('app-deck-waveform')).toBe(4);
    expect(count('.console')).toBe(0);
    expect(count('app-deck-head')).toBe(0);
    expect(count('app-console-mixer')).toBe(0);
  });

  it('leaves the waves to a screen of their own that shows them alone', async () => {
    const { count } = await shown(null, { open: true, content: 'waves' });
    expect(count('app-deck-waveform')).toBe(0);
    expect(count('app-deck-head')).toBe(2);
    expect(count('app-console-mixer')).toBe(1);
  });

  it('keeps its waves when that screen shows the decks as well', async () => {
    const { count } = await shown(null, { open: true, content: 'wavesAndDecks' });
    expect(count('app-deck-waveform')).toBe(4);
  });

  it('keeps its waves when that screen is closed', async () => {
    const { count } = await shown(null, { open: false, content: 'waves' });
    expect(count('app-deck-waveform')).toBe(4);
  });

  it('mirrors the controls of the deck on the right', async () => {
    const { element } = await shown();
    const hands = element.querySelectorAll('.hands');
    expect(hands[0].classList).not.toContain('mirror');
    expect(hands[1].classList).toContain('mirror');
  });
});

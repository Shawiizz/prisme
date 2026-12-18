import { Component, Directive, booleanAttribute, input, signal } from '@angular/core';
import { TestBed } from '@angular/core/testing';
import { LayerService } from '../../../core/services/layer.service';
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
}

@Component({ selector: 'app-deck-pads', template: '' })
class PadsStub {
  readonly deck = input.required<number>();
  readonly mirror = input(false, { transform: booleanAttribute });
}

@Component({ selector: 'app-deck-play', template: '' })
class PlayStub {
  readonly deck = input.required<number>();
  readonly mirror = input(false, { transform: booleanAttribute });
}

describe('DecksScreen', () => {
  beforeEach(() => {
    localStorage.clear();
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

  async function shown() {
    const { DecksScreen } = await import('./decks-screen');
    TestBed.overrideComponent(DecksScreen, {
      set: {
        imports: [
          DropTargetStub,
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
      providers: [{ provide: LayerService, useValue: { decks: signal([0, 1]) } }],
    });
    const fixture = TestBed.createComponent(DecksScreen);
    fixture.detectChanges();
    const element = fixture.nativeElement as HTMLElement;
    const count = (selector: string) => element.querySelectorAll(selector).length;
    const hide = (part: ViewPart) => {
      TestBed.inject(ViewService).toggle(part);
      fixture.detectChanges();
    };
    return { element, count, hide };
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

  it('mirrors the controls of the deck on the right', async () => {
    const { element } = await shown();
    const hands = element.querySelectorAll('.hands');
    expect(hands[0].classList).not.toContain('mirror');
    expect(hands[1].classList).toContain('mirror');
  });
});

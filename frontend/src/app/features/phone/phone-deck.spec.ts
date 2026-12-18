import { ComponentFixture, TestBed } from '@angular/core/testing';
import { EngineService } from '../../core/services/engine.service';
import { PhoneDeck } from './phone-deck';
import type { DeckStatus, EngineStatus, TrackInfo } from '../../core/models/backend';

describe('PhoneDeck', () => {
  let fixture: ComponentFixture<unknown>;
  const engine = () => TestBed.inject(EngineService);
  beforeEach(() => {
    fixture = TestBed.createComponent(PhoneDeck);
  });

  const show = (status: Partial<DeckStatus>, track: Partial<TrackInfo> | null = null) => {
    const deck = {
      playing: false,
      positionS: 0,
      remainingS: null,
      sync: { state: 'off', leader: false },
      ending: 'off',
      ...status,
    };
    engine().status.set({ decks: [deck] } as unknown as EngineStatus);
    engine().tracks.update((tracks) => [track as TrackInfo | null, ...tracks.slice(1)]);
    (fixture as ComponentFixture<{ deck: number }>).componentRef.setInput('deck', 0);
    fixture.detectChanges();
  };
  const text = (selector: string) =>
    (fixture.nativeElement as HTMLElement).querySelector(selector)?.textContent?.trim();
  const flags = () =>
    [...(fixture.nativeElement as HTMLElement).querySelectorAll('.flag')].map((f) =>
      f.textContent?.trim(),
    );

  it('reads the time left and the time played in whole seconds', () => {
    show({ playing: true, remainingS: 126.2, positionS: 41.9 });
    expect(text('.pr-readout__value')).toBe('−2:07');
    expect(text('.played')).toContain('0:41');
  });

  it('has no time left without a track', () => {
    show({});
    expect(text('.pr-readout__value')).toBe('—');
    expect(text('.names')).toBe('No track loaded');
  });

  it('names what plays and what is paused', () => {
    show({ playing: true });
    expect(text('.state')).toBe('Playing');
    expect(fixture.nativeElement.querySelector('.pr-tile--outline')).toBeNull();
    show({ playing: false });
    expect(text('.state')).toBe('Paused');
    expect(fixture.nativeElement.querySelector('.pr-tile--outline')).not.toBeNull();
  });

  it('tells the sync it holds and the lead, and nothing when it has neither', () => {
    show({});
    expect(flags()).toEqual([]);
    show({ sync: { state: 'matched', leader: false } } as Partial<DeckStatus>);
    expect(flags()).toEqual(['SYNC']);
    expect(fixture.nativeElement.querySelector('.flag.on')).toBeNull();
    show({ sync: { state: 'locked', leader: true } } as Partial<DeckStatus>);
    expect(flags()).toEqual(['SYNC', 'MASTER']);
    expect(fixture.nativeElement.querySelectorAll('.flag.on').length).toBe(2);
  });

  it('turns the time left amber then red near the end', () => {
    show({ remainingS: 20, ending: 'on' });
    expect(fixture.nativeElement.querySelector('.pr-readout--warn')).not.toBeNull();
    show({ remainingS: 5, ending: 'soon' });
    expect(fixture.nativeElement.querySelector('.pr-readout--alert')).not.toBeNull();
  });
});

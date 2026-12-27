import { TestBed } from '@angular/core/testing';
import { ViewService } from './view.service';

describe('ViewService', () => {
  beforeEach(() => localStorage.clear());
  afterEach(() => localStorage.clear());

  const service = () => TestBed.inject(ViewService);

  it('shows every part at first', () => {
    const view = service();
    expect([view.overviews(), view.stems(), view.pads(), view.loops()]).toEqual([
      true,
      true,
      true,
      true,
    ]);
    expect([view.mixer(), view.eq(), view.side(), view.whole()]).toEqual([true, true, true, true]);
  });

  it('takes a part off and puts it back', () => {
    const view = service();
    view.toggle('pads');
    expect(view.pads()).toBe(false);
    expect(view.whole()).toBe(false);
    expect(view.has('stems')).toBe(true);
    view.toggle('pads');
    expect(view.pads()).toBe(true);
  });

  it('keeps what was taken off for the next start', () => {
    const view = service();
    view.toggle('eq');
    view.toggle('side');
    TestBed.tick();
    TestBed.resetTestingModule();
    const next = service();
    expect([next.eq(), next.side(), next.pads()]).toEqual([false, false, true]);
  });

  it('shows every part again on reset', () => {
    const view = service();
    view.toggle('overviews');
    view.toggle('mixer');
    view.reset();
    expect(view.whole()).toBe(true);
    TestBed.tick();
    expect(JSON.parse(localStorage.getItem('prisme.view') ?? '{}')).toMatchObject({
      overviews: true,
      mixer: true,
    });
  });

  it('keeps the height of the waves for each number of decks, until the reset', () => {
    const view = service();
    view.resizeWaves(2, 60);
    view.resizeWaves(4, 40);
    expect(view.whole()).toBe(false);
    TestBed.tick();
    TestBed.resetTestingModule();
    const next = service();
    expect([next.waveHeight(2), next.waveHeight(4)]).toEqual([60, 40]);
    next.resizeWaves(4, null);
    expect([next.waveHeight(2), next.waveHeight(4)]).toEqual([60, null]);
    next.reset();
    expect([next.waveHeight(2), next.whole()]).toEqual([null, true]);
  });

  it('shows a part it knows nothing of', () => {
    localStorage.setItem('prisme.view', JSON.stringify({ pads: 'no', stems: false }));
    const view = service();
    expect([view.pads(), view.stems()]).toEqual([true, false]);
  });
});

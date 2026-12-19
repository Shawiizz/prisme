import { Showing, playedStep } from './frames';

describe('Showing', () => {
  const track = { title: 'a' };

  it('is new the first time, then only when a value changes', () => {
    const showing = new Showing();
    expect(showing.start().with(track).with(1.5).isNew()).toBe(true);
    expect(showing.start().with(track).with(1.5).isNew()).toBe(false);
    expect(showing.start().with(track).with(1.6).isNew()).toBe(true);
    expect(
      showing
        .start()
        .with({ ...track })
        .with(1.6)
        .isNew(),
    ).toBe(true);
  });

  it('is new with fewer or more values', () => {
    const showing = new Showing();
    showing.start().with(1).with(undefined).isNew();
    expect(showing.start().with(1).isNew()).toBe(true);
    expect(showing.start().with(1).with(undefined).isNew()).toBe(true);
  });

  it('is new after being forgotten', () => {
    const showing = new Showing();
    showing.start().with(1).isNew();
    showing.forget();
    expect(showing.start().with(1).isNew()).toBe(true);
  });
});

describe('playedStep', () => {
  it('moves by half a pixel along the bar, not with every instant', () => {
    expect(playedStep(0, 200, 1000)).toBe(0);
    expect(playedStep(0.05, 200, 1000)).toBe(0);
    expect(playedStep(0.1, 200, 1000)).toBe(1);
    expect(playedStep(100, 200, 1000)).toBe(1000);
  });

  it('is nothing for a track without a duration', () => {
    expect(playedStep(12, 0, 1000)).toBe(0);
  });
});

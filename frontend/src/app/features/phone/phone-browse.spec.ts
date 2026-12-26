import { TestBed } from '@angular/core/testing';
import { IDLE_MS, PhoneBrowse } from './phone-browse';

describe('PhoneBrowse', () => {
  let browse: PhoneBrowse;
  beforeEach(() => {
    vi.useFakeTimers();
    TestBed.configureTestingModule({ providers: [PhoneBrowse] });
    browse = TestBed.inject(PhoneBrowse);
  });
  afterEach(() => vi.useRealTimers());

  it('goes once nothing was done in it for a while', () => {
    browse.show();
    vi.advanceTimersByTime(IDLE_MS - 1);
    expect(browse.open()).toBe(true);
    vi.advanceTimersByTime(1);
    expect(browse.open()).toBe(false);
  });

  it('starts its time anew with each thing done in it', () => {
    browse.show();
    vi.advanceTimersByTime(IDLE_MS - 1);
    browse.keep();
    vi.advanceTimersByTime(IDLE_MS - 1);
    expect(browse.open()).toBe(true);
    vi.advanceTimersByTime(1);
    expect(browse.open()).toBe(false);
  });

  it('stays while something holds it, and goes a while after it lets go', () => {
    browse.show();
    const release = browse.hold();
    vi.advanceTimersByTime(IDLE_MS * 3);
    expect(browse.open()).toBe(true);
    release();
    vi.advanceTimersByTime(IDLE_MS);
    expect(browse.open()).toBe(false);
  });

  it('stays once brought up by hand, until it is sent away', () => {
    browse.show();
    browse.toggle(true);
    browse.toggle(true);
    browse.show();
    vi.advanceTimersByTime(IDLE_MS * 3);
    expect(browse.open()).toBe(true);
    browse.hide();
    browse.show();
    vi.advanceTimersByTime(IDLE_MS);
    expect(browse.open()).toBe(false);
  });

  it('is shown and hidden in turn, and a hidden one never comes back by itself', () => {
    browse.toggle();
    expect(browse.open()).toBe(true);
    browse.toggle();
    expect(browse.open()).toBe(false);
    browse.keep();
    vi.advanceTimersByTime(IDLE_MS * 2);
    expect(browse.open()).toBe(false);
  });
});

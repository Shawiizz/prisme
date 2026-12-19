import { signal } from '@angular/core';
import { TestBed } from '@angular/core/testing';
import { GIVE_UP_MS, SETTLE_MS, ownValue } from './own-value';

describe('ownValue', () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => vi.useRealTimers());

  function made(held = signal(false)) {
    const value = signal(0.5);
    const own = TestBed.runInInjectionContext(() => ownValue(value, held));
    return { value, own, held };
  }

  it('follows the backend while nothing moves it', () => {
    const { value, own } = made();
    value.set(0.7);
    expect(own.current()).toBe(0.7);
  });

  it('keeps its own value through the older echoes of quick steps, until the backend tells it', () => {
    const { value, own } = made();
    own.current.set(0.52);
    own.moved();
    own.current.set(0.54);
    own.moved();
    value.set(0.52);
    expect(own.current()).toBe(0.54);
    vi.advanceTimersByTime(SETTLE_MS);
    expect(own.current(), 'an older echo, long after').toBe(0.54);
    value.set(0.54);
    expect(own.current()).toBe(0.54);
    value.set(0.8);
    expect(own.current(), 'the backend again').toBe(0.8);
  });

  it('does not take the backend until the least time is over, even when it tells the value', () => {
    const { value, own } = made();
    own.current.set(0.6);
    own.moved();
    value.set(0.6);
    expect(own.current()).toBe(0.6);
    value.set(0.9);
    expect(own.current()).toBe(0.6);
    vi.advanceTimersByTime(SETTLE_MS);
    expect(own.current(), 'it told the value, then went on to another').toBe(0.9);
  });

  it('goes back to the backend that never tells the value, after a while', () => {
    const { value, own } = made();
    own.current.set(0.6);
    own.moved();
    value.set(0.4);
    vi.advanceTimersByTime(GIVE_UP_MS - 1);
    expect(own.current()).toBe(0.6);
    vi.advanceTimersByTime(1);
    expect(own.current()).toBe(0.4);
  });

  it('keeps the pointer value while held, and after it is let go until the backend tells it', () => {
    const { value, own, held } = made();
    held.set(true);
    own.current.set(0.9);
    own.moved();
    vi.advanceTimersByTime(GIVE_UP_MS * 2);
    value.set(0.6);
    expect(own.current(), 'held').toBe(0.9);
    held.set(false);
    own.moved();
    value.set(0.8);
    expect(own.current(), 'just let go').toBe(0.9);
    vi.advanceTimersByTime(SETTLE_MS);
    expect(own.current(), 'the echo is still behind').toBe(0.9);
    value.set(0.9);
    expect(own.current()).toBe(0.9);
    value.set(0.3);
    expect(own.current(), 'the backend again').toBe(0.3);
  });
});

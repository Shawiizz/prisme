import { TestBed } from '@angular/core/testing';
import { ToastService } from './toast.service';

describe('ToastService', () => {
  let toasts: ToastService;
  const texts = () => toasts.shown().map((t) => t.text);

  beforeEach(() => {
    vi.useFakeTimers();
    toasts = TestBed.inject(ToastService);
  });

  afterEach(() => vi.useRealTimers());

  it('lets a toast go after a few seconds, an error a little later', () => {
    toasts.show('Added');
    toasts.show('Failed', 'error');
    vi.advanceTimersByTime(4000);
    expect(texts()).toEqual(['Failed']);
    vi.advanceTimersByTime(3000);
    expect(texts()).toEqual([]);
  });

  it('shows the same words once, for as long again', () => {
    toasts.show('Deck A is playing', 'refusal');
    vi.advanceTimersByTime(3000);
    toasts.show('Deck A is playing', 'refusal');
    vi.advanceTimersByTime(3000);
    expect(texts()).toEqual(['Deck A is playing']);
    vi.advanceTimersByTime(1000);
    expect(texts()).toEqual([]);
  });

  it('keeps the three latest, the oldest let go', () => {
    ['a', 'b', 'c', 'd'].forEach((text) => toasts.show(text));
    expect(texts()).toEqual(['b', 'c', 'd']);
    vi.advanceTimersByTime(4000);
    expect(texts()).toEqual([]);
  });

  it('lets a toast touched go at once', () => {
    toasts.show('a');
    toasts.close(toasts.shown()[0].id);
    expect(texts()).toEqual([]);
  });
});

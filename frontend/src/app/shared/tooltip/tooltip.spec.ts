import { TestBed } from '@angular/core/testing';
import { Tooltip } from './tooltip';

describe('Tooltip', () => {
  let button: HTMLButtonElement;
  let tip: HTMLElement;
  const changed = () => new Promise((done) => setTimeout(done));
  const over = (element: Element) =>
    element.dispatchEvent(
      Object.assign(new Event('pointerover', { bubbles: true }), {
        pointerType: 'mouse',
        clientX: 0,
        clientY: 0,
      }),
    );

  beforeEach(() => {
    button = document.body.appendChild(document.createElement('button'));
    button.title = 'Match the key';
    const fixture = TestBed.createComponent(Tooltip);
    fixture.detectChanges();
    tip = fixture.nativeElement.querySelector('.tip');
  });
  afterEach(() => {
    button.remove();
    vi.useRealTimers();
  });

  it('leaves the system no title to show on what has the focus, even one given anew', async () => {
    button.focus();
    expect(button.hasAttribute('title')).toBe(false);
    button.title = 'Key matched';
    await changed();
    expect(button.hasAttribute('title')).toBe(false);
    button.blur();
    expect(button.title).toBe('Key matched');
  });

  it('still shows its own tip on what has the focus, which keeps none for the system after', () => {
    vi.useFakeTimers();
    button.focus();
    over(button);
    vi.advanceTimersByTime(500);
    expect([tip.hidden, tip.textContent]).toEqual([false, 'Match the key']);
    over(document.body);
    expect([tip.hidden, button.hasAttribute('title')]).toEqual([true, false]);
    button.blur();
    expect(button.title).toBe('Match the key');
  });
});

import { TestBed } from '@angular/core/testing';
import { Fader } from './fader';

describe('Fader', () => {
  afterEach(() => vi.restoreAllMocks());

  /** A fader at `value` with a magnet, 200 px of travel, the values it sends. */
  function shown(value: number) {
    const fixture = TestBed.createComponent(Fader);
    fixture.componentRef.setInput('value', value);
    fixture.componentRef.setInput('magnet', true);
    fixture.detectChanges();
    const host = fixture.nativeElement as HTMLElement;
    vi.spyOn(host, 'getBoundingClientRect').mockReturnValue(
      DOMRect.fromRect({ x: 0, y: 0, width: 214, height: 24 }),
    );
    host.setPointerCapture = () => undefined;
    host.releasePointerCapture = () => undefined;
    const sent: number[] = [];
    fixture.componentInstance.valueChange.subscribe((v) => sent.push(v));
    /** The cap grabbed at its middle, then slid by `by` px. */
    const slid = (by: number, shiftKey = false) => {
      const cap = host.querySelector('.cap')!;
      const x = 7 + value * 200;
      cap.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true, button: 0, clientX: x }));
      host.dispatchEvent(new PointerEvent('pointermove', { clientX: x + by, shiftKey }));
      host.dispatchEvent(new PointerEvent('pointerup', {}));
    };
    return { sent, slid };
  }

  it('leaves the cap at the middle when the hand brings it near', () => {
    const { sent, slid } = shown(0.4);
    slid(15);
    expect(sent).toEqual([0.5]);
  });

  it('lets the cap go by the middle a little farther', () => {
    const { sent, slid } = shown(0.4);
    slid(28);
    expect(sent[0]).toBeCloseTo(0.54);
  });

  it('lets Shift move the cap finely by the middle', () => {
    const { sent, slid } = shown(0.4);
    slid(60, true);
    expect(sent[0]).toBeCloseTo(0.475);
  });
});

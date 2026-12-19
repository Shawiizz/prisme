import { TestBed } from '@angular/core/testing';
import { Fader } from './fader';

describe('Fader', () => {
  afterEach(() => vi.restoreAllMocks());

  /** A fader at `value` with 200 px of travel, the values it sends. */
  function shown(value: number, inputs: Record<string, unknown> = {}) {
    const fixture = TestBed.createComponent(Fader);
    fixture.componentRef.setInput('value', value);
    for (const [name, input] of Object.entries(inputs)) fixture.componentRef.setInput(name, input);
    fixture.detectChanges();
    const host = fixture.nativeElement as HTMLElement;
    const vertical = inputs['orientation'] === 'vertical';
    const [width, height] = vertical ? [24, 210] : [216, 18];
    vi.spyOn(host, 'getBoundingClientRect').mockReturnValue(
      DOMRect.fromRect({ x: 0, y: 0, width, height }),
    );
    host.setPointerCapture = () => undefined;
    host.releasePointerCapture = () => undefined;
    const sent: number[] = [];
    fixture.componentInstance.valueChange.subscribe((v) => sent.push(v));
    /** The cap grabbed at its middle, then slid by `by` px along the travel. */
    const slid = (by: number, shiftKey = false) => {
      const cap = host.querySelector('.cap')!;
      const along = (vertical ? 5 : 7) + value * 200;
      const at = (px: number) => (vertical ? { clientY: 210 - px } : { clientX: px });
      cap.dispatchEvent(
        new PointerEvent('pointerdown', { bubbles: true, button: 0, ...at(along + 1) }),
      );
      host.dispatchEvent(new PointerEvent('pointermove', { ...at(along + 1 + by), shiftKey }));
      host.dispatchEvent(new PointerEvent('pointerup', {}));
    };
    return { host, sent, slid };
  }

  it('leaves the cap at the middle when the hand brings it near', () => {
    const { sent, slid } = shown(0.4, { magnet: true });
    slid(19);
    expect(sent).toEqual([0.5]);
  });

  it('lets the cap go by the middle a little farther', () => {
    const { sent, slid } = shown(0.4, { magnet: true });
    slid(28);
    expect(sent[0]).toBeCloseTo(0.54);
  });

  it('lets Shift move the cap finely by the middle', () => {
    const { sent, slid } = shown(0.4, { magnet: true });
    slid(60, true);
    expect(sent[0]).toBeCloseTo(0.475);
  });

  it('rises as the hand goes up, when vertical', () => {
    const { sent, slid } = shown(0.4, { orientation: 'vertical' });
    slid(40);
    expect(sent[0]).toBeCloseTo(0.6);
  });

  it('lights its rail up to the cap, or from the middle when centred', () => {
    const lit = (value: number, centered: boolean) => {
      const { host } = shown(value, { orientation: 'vertical', centered });
      return ['--lit-from', '--lit-to'].map((name) => host.style.getPropertyValue(name));
    };
    expect(lit(0.25, false)).toEqual(['0', '0.25']);
    expect(lit(0.25, true)).toEqual(['0.25', '0.5']);
    expect(lit(0.75, true)).toEqual(['0.5', '0.75']);
  });

  it('goes back to its default on a double click', () => {
    const { host, sent } = shown(0.4, { defaultValue: 1 });
    host.dispatchEvent(new MouseEvent('dblclick'));
    expect(sent).toEqual([1]);
  });

  it('moves by a step with the arrow keys and a finer one with Shift', () => {
    const { host, sent } = shown(0.5);
    host.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowUp' }));
    host.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowDown', shiftKey: true }));
    expect(sent[0]).toBeCloseTo(0.51);
    expect(sent[1]).toBeCloseTo(0.5075);
  });
});

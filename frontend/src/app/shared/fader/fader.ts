import {
  Component,
  ElementRef,
  booleanAttribute,
  computed,
  inject,
  input,
  output,
} from '@angular/core';
import { ownValue } from '../own-value';

/** Size of the cap along the travel (pixels): the track runs between its two centres. */
const CAP = { vertical: 10, horizontal: 16 };
/** Shift: a gesture moves the fader four times less. */
const FINE = 0.25;
/** Steps of the keyboard and the wheel, as a share of the travel. */
const STEP = 0.01;
const PAGE = 0.1;
/** With a magnet, the cap held at the middle this near it (pixels). */
const MAGNET = 2;

/**
 * A fader like a mixer's: a thin rail and a light cap with a dark line, with a detent at the middle
 * when `centered`; a channel's rail is lit up to its cap, a centred one's from the middle. Drag it (Shift for fine moves), click the rail to jump, scroll, use the arrow
 * keys, double-click to go back to `defaultValue`. With `magnet`, a hand bringing the cap near
 * the middle leaves it there, unless Shift moves it finely. Vertical, it is a channel's fader
 * (a 24 px cap on a 2 px rail); horizontal, a crossfader (a 16 px square cap on a 2 px rail).
 */
@Component({
  selector: 'app-fader',
  template: `
    <div class="rail">
      @if (centered()) {
        <i class="detent"></i>
      }
    </div>
    <div class="cap"><i></i></div>
  `,
  styles: `
    :host {
      position: relative;
      display: block;
      min-width: 0;
      min-height: 0;
      touch-action: none;
      cursor: pointer;
      outline: none;
    }
    :host(:not(.vertical)) {
      height: 16px;
    }
    :host(.vertical) {
      width: 24px;
    }
    :host(:focus-visible) .cap {
      outline: 2px solid var(--pr-light);
      outline-offset: 2px;
    }
    :host(.disabled) {
      cursor: default;
      .cap {
        background: var(--pr-line-2);
      }
    }
    .rail {
      position: absolute;
      border-radius: 3px;
      background: var(--pr-line-2);
    }
    :host(:not(.vertical)) .rail {
      left: calc(var(--cap) / 2);
      right: calc(var(--cap) / 2);
      top: calc(50% - 1px);
      height: 2px;
    }
    // between the two centres of the cap, or longer (--over, each way), lit where it travels
    :host(.vertical) .rail {
      --past: var(--over, 0px);
      --travel: calc(100% - 2 * var(--past));
      inset: calc(var(--cap) / 2 - var(--past)) calc(50% - var(--rail, 2px) / 2);
      background: linear-gradient(
        to top,
        var(--pr-line-2) calc(var(--past) + var(--lit-from) * var(--travel)),
        var(--pr-light) 0 calc(var(--past) + var(--lit-to) * var(--travel)),
        var(--pr-line-2) 0
      );
    }
    .detent {
      position: absolute;
      background: var(--pr-text-3);
    }
    :host(:not(.vertical)) .detent {
      left: calc(50% - 0.5px);
      top: -4px;
      width: 1px;
      height: 10px;
    }
    :host(.vertical) .detent {
      top: calc(50% - 0.5px);
      left: calc(50% - 4px);
      height: 1px;
      width: 8px;
    }
    .cap {
      position: absolute;
      display: grid;
      place-items: center;
      border-radius: var(--pr-radius-sm);
      background: var(--pr-light);
      i {
        display: block;
        background: var(--pr-on-light);
      }
    }
    :host(:hover:not(.disabled)) .cap,
    :host(.grabbed) .cap {
      background: var(--pr-light-hover);
    }
    :host(:not(.vertical)) .cap {
      top: 0;
      bottom: 0;
      width: var(--cap);
      left: calc(var(--at) * (100% - var(--cap)));
      i {
        width: 2px;
        height: 10px;
      }
    }
    :host(.vertical) .cap {
      left: 0;
      right: 0;
      height: var(--cap);
      bottom: calc(var(--at) * (100% - var(--cap)));
      i {
        height: 2px;
        width: 14px;
      }
    }
  `,
  host: {
    role: 'slider',
    '[attr.tabindex]': 'disabled() ? -1 : 0',
    '[attr.aria-label]': 'label() || null',
    '[attr.aria-orientation]': 'orientation()',
    '[attr.aria-valuemin]': 'min()',
    '[attr.aria-valuemax]': 'max()',
    '[attr.aria-valuenow]': 'current()',
    '[attr.aria-disabled]': 'disabled()',
    '[class.vertical]': "orientation() === 'vertical'",
    '[class.disabled]': 'disabled()',
    '[style.--cap.px]': 'cap()',
    '[style.--at]': 'fraction()',
    '[style.--lit-from]': 'lit().from',
    '[style.--lit-to]': 'lit().to',
    '[class.grabbed]': 'grabbed !== null',
    '(pointerdown)': 'grab($event)',
    '(pointermove)': 'drag($event)',
    '(pointerup)': 'release($event)',
    '(pointercancel)': 'release($event)',
    '(dblclick)': 'set(defaultValue())',
    '(wheel)': 'scroll($event)',
    '(keydown)': 'key($event)',
  },
})
export class Fader {
  readonly value = input.required<number>();
  readonly min = input(0);
  readonly max = input(1);
  readonly defaultValue = input(0);
  /** A detent at the middle (crossfader). */
  readonly centered = input(false, { transform: booleanAttribute });
  readonly orientation = input<'horizontal' | 'vertical'>('horizontal');
  readonly disabled = input(false, { transform: booleanAttribute });
  /** Held at the middle near it (crossfader). */
  readonly magnet = input(false, { transform: booleanAttribute });
  /** Size of its cap along the travel (pixels), if not the usual. */
  readonly capSize = input<number | null>(null);
  readonly label = input('');
  readonly valueChange = output<number>();

  private readonly host = inject(ElementRef<HTMLElement>);
  protected grabbed: { pointer: number; fraction: number } | null = null;
  /** Follows the input, and moves at once with the gestures; held and a moment after, its own,
   * the input's echoes of older values coming in between. */
  private readonly own = ownValue(this.value, () => this.grabbed !== null);
  protected readonly current = this.own.current;
  protected readonly fraction = computed(() => this.toFraction(this.current()));
  protected readonly cap = computed(() => this.capSize() ?? CAP[this.orientation()]);
  /** The stretch of the rail that is lit: up to the cap, or from the middle to it when `centered`. */
  protected readonly lit = computed(() => {
    const at = this.fraction();
    return this.centered()
      ? { from: Math.min(at, 0.5), to: Math.max(at, 0.5) }
      : { from: 0, to: at };
  });

  grab(event: PointerEvent) {
    if (this.disabled() || event.button !== 0) return;
    this.host.nativeElement.setPointerCapture(event.pointerId);
    const onCap = (event.target as Element).closest('.cap') !== null;
    const pointer = this.pointerFraction(event);
    // grabbing the cap keeps it under the pointer; the track makes it jump there
    if (!onCap) this.setFraction(this.attracted(pointer, event));
    this.grabbed = { pointer, fraction: onCap ? this.fraction() : pointer };
  }

  drag(event: PointerEvent) {
    if (!this.grabbed) return;
    const moved =
      (this.pointerFraction(event) - this.grabbed.pointer) * (event.shiftKey ? FINE : 1);
    this.setFraction(this.attracted(this.grabbed.fraction + moved, event));
  }

  release(event: PointerEvent) {
    if (!this.grabbed) return;
    this.host.nativeElement.releasePointerCapture(event.pointerId);
    this.grabbed = null;
    this.own.moved();
  }

  scroll(event: WheelEvent) {
    if (this.disabled()) return;
    event.preventDefault();
    this.setFraction(this.fraction() - Math.sign(event.deltaY) * STEP);
  }

  key(event: KeyboardEvent) {
    if (this.disabled()) return;
    const steps: Record<string, number> = {
      ArrowUp: STEP,
      ArrowRight: STEP,
      ArrowDown: -STEP,
      ArrowLeft: -STEP,
      PageUp: PAGE,
      PageDown: -PAGE,
    };
    if (event.key in steps) {
      this.setFraction(this.fraction() + steps[event.key] * (event.shiftKey ? FINE : 1));
    } else if (event.key === 'Home') {
      this.setFraction(0);
    } else if (event.key === 'End') {
      this.setFraction(1);
    } else {
      return;
    }
    event.preventDefault();
    event.stopPropagation();
  }

  set(value: number) {
    if (this.disabled()) return;
    this.setFraction(this.toFraction(value));
  }

  private setFraction(fraction: number) {
    const f = Math.min(Math.max(fraction, 0), 1);
    const value = this.min() + f * (this.max() - this.min());
    if (value === this.current()) return;
    this.current.set(value);
    this.own.moved();
    this.valueChange.emit(value);
  }

  private toFraction(value: number): number {
    const span = this.max() - this.min();
    return span > 0 ? Math.min(Math.max((value - this.min()) / span, 0), 1) : 0;
  }

  /** The middle where the hand brings the cap near it, with a magnet. */
  private attracted(fraction: number, event: PointerEvent): number {
    if (!this.magnet() || event.shiftKey) return fraction;
    const rect = this.host.nativeElement.getBoundingClientRect();
    const travel = (this.orientation() === 'vertical' ? rect.height : rect.width) - this.cap();
    const reach = MAGNET / travel;
    return Math.abs(fraction - 0.5) < reach ? 0.5 : fraction;
  }

  /** Where the pointer is along the travel, 0 at the start (left, or bottom). */
  private pointerFraction(event: PointerEvent): number {
    const rect = this.host.nativeElement.getBoundingClientRect();
    const cap = this.cap();
    return this.orientation() === 'vertical'
      ? (rect.bottom - cap / 2 - event.clientY) / (rect.height - cap)
      : (event.clientX - rect.left - cap / 2) / (rect.width - cap);
  }
}

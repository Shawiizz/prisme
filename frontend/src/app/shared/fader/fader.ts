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
const SLOT_CAP = 16;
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
 * (a 24 px cap on a 2 px rail); horizontal, a crossfader (a 16 px square cap on a 2 px rail). A
 * `slot` is a turntable's pitch: a bed as wide as the fader, marked along its edges.
 */
@Component({
  selector: 'app-fader',
  template: `
    <div class="rail">
      @if (slot()) {
        <i class="marks"></i>
      }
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
    :host(.vertical) .rail {
      top: calc(var(--cap) / 2);
      bottom: calc(var(--cap) / 2);
      left: calc(50% - 1px);
      width: 2px;
      background: linear-gradient(
        to top,
        var(--pr-line-2) calc(var(--lit-from) * 100%),
        var(--pr-light) 0 calc(var(--lit-to) * 100%),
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
      left: -3px;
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
    :host(.slot) {
      width: 100%;
      height: 100%;
      box-sizing: border-box;
      border: 1px solid var(--pr-line-2);
      border-radius: var(--pr-radius);
      background: var(--pr-void);
      .rail {
        inset: calc(var(--cap) / 2 + 2px) 0;
        width: auto;
        border-radius: 0;
        background: linear-gradient(
          to top,
          transparent calc(var(--lit-from) * 100%),
          color-mix(in srgb, var(--pr-light) 30%, transparent) 0 calc(var(--lit-to) * 100%),
          transparent 0
        );
      }
      // the marks of the travel on both edges: every eighth, the middle all across
      .marks {
        --mark: repeating-linear-gradient(
            to bottom,
            var(--pr-text-3) 0 1px,
            transparent 0 calc((100% - 1px) / 8)
          )
          no-repeat;
        position: absolute;
        inset: 0;
        background:
          var(--mark) left / 5px 100%,
          var(--mark) right / 5px 100%;
      }
      .detent {
        left: 0;
        width: 100%;
        background: var(--pr-text-2);
      }
      .cap {
        inset-inline: 2px;
        bottom: calc(2px + var(--at) * (100% - var(--cap) - 4px));
        box-shadow: 0 1px 4px var(--pr-shadow);
        i {
          width: 60%;
        }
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
    '[class.slot]': 'slot()',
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
  /** A bed as wide as it is, not a rail (the pitch). */
  readonly slot = input(false, { transform: booleanAttribute });
  readonly label = input('');
  readonly valueChange = output<number>();

  private readonly host = inject(ElementRef<HTMLElement>);
  protected grabbed: { pointer: number; fraction: number } | null = null;
  /** Follows the input, and moves at once with the gestures; held and a moment after, its own,
   * the input's echoes of older values coming in between. */
  private readonly own = ownValue(this.value, () => this.grabbed !== null);
  protected readonly current = this.own.current;
  protected readonly fraction = computed(() => this.toFraction(this.current()));
  protected readonly cap = computed(() => (this.slot() ? SLOT_CAP : CAP[this.orientation()]));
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

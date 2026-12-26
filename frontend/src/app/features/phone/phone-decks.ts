import {
  Component,
  DestroyRef,
  ElementRef,
  Signal,
  booleanAttribute,
  computed,
  effect,
  inject,
  input,
  signal,
  untracked,
  viewChild,
  viewChildren,
} from '@angular/core';
import { landscape } from '../../core/orientation';
import { LayerService } from '../../core/services/layer.service';
import { TPipe } from '../../core/i18n/t.pipe';
import { DeckWaveform } from '../deck/deck-waveform/deck-waveform';
import { SettingMoved } from '../../shared/setting-moved/setting-moved';
import { deckLetter } from '../../shared/time';
import { PhoneBrowse } from './phone-browse';
import { PhoneDeck } from './phone-deck';
import { PhoneLibrary } from './phone-library';

/** A finger moving the handle this far (px) pulls the list, less is a touch. */
const DECIDE_PX = 6;
/** Let go faster than this (px/ms), the list goes on the way it was pulled, wherever it is. */
const FLING = 0.5;
/** A finger still for this long (ms) has stopped the list: it is no longer thrown. */
const STILL_MS = 80;
export const SLIDE_MS = 240;
const EASE = 'cubic-bezier(0.2, 0.8, 0.2, 1)';

/** A finger on the handle. */
interface Pull {
  pointer: number;
  /** Where it began to pull, and how far up the list was there. */
  startY: number;
  from: number;
  lastY: number;
  lastAt: number;
  /** Upwards, in px/ms. */
  speed: number;
  /** The list let go of, once it is pulled: until then the finger only touches the handle. */
  letGo: (() => void) | null;
}

/**
 * The decks on a phone, read from a step away and not touched: the figures of each deck on
 * its side, the whole tracks and the two scrolling views between them, as on the computer.
 * Upright, the tracks are under the figures for good; sideways, they come once asked for.
 * The list follows the finger that pulls its handle, and goes to the nearest end once let go:
 * down, or up over the decks, the waves flattened until the whole tracks are one over the other
 * and the figures of each deck gone to a line. The controller's knob brings it up the same way.
 * How far up it is, 0 to 1, is `--pulled` on what moves with it.
 */
@Component({
  selector: 'app-phone-decks',
  templateUrl: './phone-decks.html',
  styleUrl: './phone-decks.scss',
  host: {
    '[class.raised]': 'raised()',
    '[class.up]': 'up()',
    '[style.--shrink.px]': 'shrink()',
    '[style.--fall.px]': 'fall()',
  },
  imports: [DeckWaveform, PhoneDeck, PhoneLibrary, SettingMoved, TPipe],
})
export class PhoneDecks {
  /** A sheet covers the screen: it shows the library, which the list leaves to it. */
  readonly covered = input(false, { transform: booleanAttribute });

  protected readonly browse = inject(PhoneBrowse);
  private readonly layer = inject(LayerService);
  protected readonly wide = landscape();
  /** The two decks shown, `null` before the backend tells them. */
  protected readonly pair = computed(() => {
    const [first, second] = this.layer.decks();
    return first === undefined || second === undefined ? null : { first, second };
  });
  /** The list has left its place under the decks. */
  protected readonly raised = signal(false);
  /** The list is up and still. */
  protected readonly up = signal(false);
  protected readonly listUp = computed(() => !this.covered() && (this.raised() || !this.wide()));
  /** What the scrolling views take of the screen, given up as the list rises (px). */
  protected readonly shrink = signal(0);
  /** How far the list goes between its two ends (px). */
  protected readonly fall = signal(0);
  protected readonly letter = deckLetter;

  private readonly moving: Signal<readonly ElementRef<HTMLElement>[]> = viewChildren('moving', {
    read: ElementRef,
  });
  private readonly stage = viewChild<ElementRef<HTMLElement>>('stage');
  private readonly whole = viewChild<ElementRef<HTMLElement>>('whole');
  private readonly figures = viewChild<ElementRef<HTMLElement>>('figures');
  private readonly lines = viewChild<ElementRef<HTMLElement>>('lines');
  private pull: Pull | null = null;
  /** The finger pulled the handle: the click that follows is no touch. */
  private pulled = false;
  /** Where the list is, or goes. */
  private at = 0;
  private settled: ReturnType<typeof setTimeout> | undefined;

  constructor() {
    effect((onCleanup) => {
      const parts = [this.stage(), this.figures()].flatMap((part) => part?.nativeElement ?? []);
      if (!parts.length) return;
      const resized = new ResizeObserver(() => this.measure());
      for (const part of parts) resized.observe(part);
      onCleanup(() => resized.disconnect());
    });
    effect(() => {
      const open = this.browse.open();
      untracked(() => {
        if (!this.pull?.letGo) this.settle(open);
      });
    });
    inject(DestroyRef).onDestroy(() => {
      clearTimeout(this.settled);
      this.pull?.letGo?.();
    });
  }

  protected press(event: PointerEvent) {
    this.pulled = false;
    if (event.button !== 0 || this.pull) return;
    const { pointerId: pointer, clientY, timeStamp } = event;
    this.pull = {
      pointer,
      startY: clientY,
      from: 0,
      lastY: clientY,
      lastAt: timeStamp,
      speed: 0,
      letGo: null,
    };
    (event.currentTarget as Element).setPointerCapture(pointer);
  }

  protected move(event: PointerEvent) {
    const pull = this.pull;
    if (pull?.pointer !== event.pointerId) return;
    const { clientY, timeStamp } = event;
    if (!pull.letGo) {
      const moved = clientY - pull.startY;
      if (Math.abs(moved) < DECIDE_PX) return;
      pull.letGo = this.browse.hold();
      pull.startY += Math.sign(moved) * DECIDE_PX;
      pull.from = this.seen();
      this.lift();
    }
    const elapsed = timeStamp - pull.lastAt;
    if (elapsed > 0) pull.speed = (pull.lastY - clientY) / elapsed;
    pull.lastY = clientY;
    pull.lastAt = timeStamp;
    const far = pull.from + (pull.startY - clientY) / Math.max(this.fall(), 1);
    this.place(Math.min(Math.max(far, 0), 1));
  }

  /** Let go, the list goes the way it was thrown, else to the nearest end. */
  protected release(event: PointerEvent) {
    const pull = this.pull;
    if (pull?.pointer !== event.pointerId) return;
    this.pull = null;
    if (!pull.letGo) return;
    this.pulled = true;
    const thrown = event.timeStamp - pull.lastAt < STILL_MS && Math.abs(pull.speed) > FLING;
    const open = thrown ? pull.speed > 0 : this.at > 0.5;
    if (open) this.browse.show(true);
    else this.browse.hide();
    pull.letGo();
    this.settle(open);
  }

  /** Touched, or pressed with a key, the handle takes the list up or down. */
  protected touch() {
    if (!this.pulled) this.browse.toggle(true);
    this.pulled = false;
  }

  /** Slides the list up or down from where it is. */
  private settle(open: boolean) {
    if (!open && !this.raised()) return;
    this.lift();
    const still = matchMedia('(prefers-reduced-motion: reduce)').matches;
    const slide = still ? 0 : SLIDE_MS;
    this.place(open ? 1 : 0, slide);
    this.settled = setTimeout(() => {
      this.up.set(open);
      this.raised.set(open);
    }, slide);
  }

  /** The list leaves the end it rests at. */
  private lift() {
    clearTimeout(this.settled);
    this.raised.set(true);
    this.up.set(false);
  }

  /** The list `far` up, slid there in `ms`. */
  private place(far: number, ms = 0) {
    this.at = far;
    for (const { nativeElement } of this.moving()) {
      nativeElement.style.transition = ms ? `--pulled ${ms}ms ${EASE}` : 'none';
      nativeElement.style.setProperty('--pulled', String(far));
    }
  }

  /** How far up the list is on the screen, on its way included. */
  private seen(): number {
    const [first] = this.moving();
    const shown = first && getComputedStyle(first.nativeElement).getPropertyValue('--pulled');
    return shown ? Number(shown) : this.at;
  }

  private measure() {
    const height = (part: Signal<ElementRef<HTMLElement> | undefined>) =>
      part()?.nativeElement.offsetHeight ?? 0;
    const shrink = height(this.stage) - 2 * height(this.whole);
    this.shrink.set(shrink);
    // sideways the figures and the lines have no box here: the list rises over the waves alone
    this.fall.set(shrink + height(this.figures) - height(this.lines));
  }
}

import {
  booleanAttribute,
  Component,
  computed,
  ElementRef,
  inject,
  input,
  viewChild,
} from '@angular/core';
import { deckReadouts } from '../../../core/deck-readouts';
import { deckTempo } from '../../../core/deck-tempo';
import { DECK_MODES, deckVinyl } from '../../../core/deck-vinyl';
import { TPipe } from '../../../core/i18n/t.pipe';
import { DeckMenuService } from '../../deck/deck-menu/deck-menu.service';
import { DeckKeysService } from '../../../core/services/deck-keys.service';
import { EngineService } from '../../../core/services/engine.service';
import { AssignTarget, deckAction } from '../../../shared/assign/assign';
import { formatBeats } from '../../../shared/beats';
import { everyFrame } from '../../../shared/frames';
import { ViewService } from '../../../core/services/view.service';
import { Press } from '../../../shared/press';
import { DeckPitch } from '../deck-pitch/deck-pitch';
import { formatPitch } from '../../../shared/time';

/** The fraction digits of a tempo read ("124.00"): what is set smaller beside its whole. */
const BPM_FRACTION = 3;

/**
 * The right of a deck's third band, how it is played: its loop keys, who drives it, CUE and
 * PLAY, the platter with its tempo and the keys of slip, quantize and key lock. On a record
 * that drives the deck, CUE and PLAY are the record's.
 */
/** A record at 33⅓ turns a minute. */
const RECORD_DEGREES_PER_S = 200;
/** The steps of the ring of what has played: finer than a device pixel of the largest platter,
 * so that it is drawn again a few times a second, not with every frame. */
const RING_STEPS = 2048;

/** `played` (0 to 1) as the ring draws it. */
export function ringStep(played: number): number {
  return Math.round(played * RING_STEPS) / RING_STEPS;
}

@Component({
  selector: 'app-deck-play',
  templateUrl: './deck-play.html',
  styleUrl: './deck-play.scss',
  host: {
    '[class.mirror]': 'mirror()',
    '[class.no-loop]': '!view.loops()',
    '[class.no-pads]': '!view.pads()',
  },
  imports: [AssignTarget, DeckPitch, Press, TPipe],
})
export class DeckPlay {
  readonly deck = input.required<number>();
  /** The deck on the right of the mixer: its controls mirror the left one's, as on a booth. */
  readonly mirror = input(false, { transform: booleanAttribute });
  protected readonly menus = inject(DeckMenuService);
  protected readonly view = inject(ViewService);

  protected readonly engine = inject(EngineService);
  private readonly keys = inject(DeckKeysService);
  private readonly arc = viewChild.required<ElementRef<SVGElement>>('arc');
  private readonly mark = viewChild.required<ElementRef<SVGElement>>('mark');
  private readonly hand = viewChild.required<ElementRef<SVGElement>>('hand');
  private readonly sheen = viewChild.required<ElementRef<HTMLElement>>('sheen');
  private readonly tempo = deckTempo(this.deck);
  private readonly vinyl = deckVinyl(this.deck);
  protected readonly status = this.tempo.status;
  protected readonly settings = this.tempo.settings;
  protected readonly onRecord = this.tempo.vinyl;
  protected readonly range = this.tempo.rangePercent;
  protected readonly bpm = deckReadouts(this.deck).bpm;
  protected readonly modes = DECK_MODES;
  protected readonly mode = this.vinyl.mode;
  protected readonly vinylOffered = this.vinyl.offered;
  protected readonly signal = this.vinyl.signal;
  protected readonly signalTitle = this.vinyl.signalTitle;

  protected readonly playing = computed(() => this.status()?.playing ?? false);
  /** CUE lit at the cue point, blinking stopped elsewhere, as a CDJ's. */
  protected readonly cue = computed(() => this.status()?.lights.cue ?? 'off');
  protected readonly canMove = computed(() => this.status()?.canMove ?? false);
  protected readonly looping = computed(() => this.status()?.looping);
  protected readonly size = computed(() => formatBeats(this.settings().sizeBeats));
  protected readonly slip = computed(() => this.status()?.slipMode ?? false);
  protected readonly quantize = computed(() => this.engine.told().quantize);
  protected readonly keyLock = computed(() => this.settings().keyLock);
  /** How fast the deck plays now, scratching and brakes included: 0 at rest. */
  private readonly speed = computed(() =>
    this.status()?.playing ? (this.status()?.speed ?? 1) : 0,
  );
  protected readonly pitch = computed(() => formatPitch(this.tempo.rate(), 1));
  /** The tempo's whole, and its fraction set smaller. */
  protected readonly bpmParts = computed(() => {
    const bpm = this.bpm();
    return bpm === null
      ? { whole: '—', fraction: '' }
      : { whole: bpm.slice(0, -BPM_FRACTION), fraction: bpm.slice(-BPM_FRACTION) };
  });

  constructor() {
    let spin = 0;
    let before = performance.now();
    let turning = '';
    let hand = '';
    let ring = '';
    // the ring and the dot follow the track, the platter turns as a record at 33 rpm at the
    // speed it is played, outside change detection: only what changed is written
    everyFrame(() => {
      const now = performance.now();
      spin = (spin + ((now - before) / 1000) * RECORD_DEGREES_PER_S * this.speed()) % 360;
      before = now;
      const turned = `rotate(${spin.toFixed(1)}deg)`;
      if (turned !== turning) {
        turning = turned;
        this.mark().nativeElement.style.transform = turned;
        this.sheen().nativeElement.style.transform = turned;
      }
      const position = this.engine.livePosition(this.deck());
      const duration = this.status()?.durationS ?? 0;
      const played = position !== null && duration > 0 ? Math.min(position / duration, 1) : 0;
      const dot = `rotate(${(played * 360).toFixed(2)}deg)`;
      if (dot !== hand) {
        hand = dot;
        this.hand().nativeElement.style.transform = dot;
      }
      const dashes = `${ringStep(played)} 1`;
      if (dashes !== ring) {
        ring = dashes;
        this.arc().nativeElement.style.strokeDasharray = dashes;
      }
    });
  }

  protected action(name: string): string {
    return deckAction(this.deck(), name);
  }

  protected choose(event: Event) {
    const value = (event.target as HTMLSelectElement).value;
    const mode = DECK_MODES.find((m) => m.id === value);
    if (mode) this.vinyl.setMode(mode.id);
  }

  protected resize(factor: 0.5 | 2) {
    this.keys.resizeLoop(this.deck(), factor);
  }

  protected autoLoop() {
    this.keys.autoLoop(this.deck());
  }

  protected manualLoop() {
    this.keys.manualLoop(this.deck());
  }

  protected cueDown() {
    this.engine.press(this.deck(), 'cue');
  }

  protected cueUp() {
    this.engine.press(this.deck(), 'cue', false);
  }

  protected toggleSlip() {
    this.keys.setSlip(this.deck(), !this.slip());
  }

  protected toggleQuantize() {
    this.keys.setQuantize(!this.quantize());
  }

  protected toggleKeyLock() {
    this.engine.setKeyLock(this.deck(), !this.keyLock());
  }
}

import {
  Component,
  DestroyRef,
  ElementRef,
  booleanAttribute,
  computed,
  effect,
  inject,
  input,
  signal,
  untracked,
  viewChild,
} from '@angular/core';
import { beatsAt, timeOf } from '../../../core/beat-grid';
import { t } from '../../../core/i18n/i18n';
import { PreferencesService } from '../../../core/services/preferences.service';
import { fitToDevicePixels, forgetCanvas } from '../../../shared/device-pixels';
import { Showing, everyFrame, playedStep } from '../../../shared/frames';
import { palette } from '../../../shared/palette';
import { EngineService } from '../../../core/services/engine.service';
import { StemActivityService } from '../../../core/services/stem-activity.service';
import { StemWaveService } from '../../../core/services/stem-wave.service';
import { partsOfLanes } from '../../../shared/stem-parts';
import { StemFade } from '../../../shared/stem-fade';
import { sameStemWave, type StemWave } from '../../../shared/wave-stems';
import { WaveformOverlay, WaveformPainter } from './waveform-painter';
import { Handle, handleAt } from './waveform-handles';
import { WaveLoad, type Loaded } from './wave-load';
import { sameSlot } from '../../../core/cues';
import { sameItems } from '../../../core/same';
import { TPipe } from '../../../core/i18n/t.pipe';
import type { Waveform } from '../../../core/models/engine';
import type { Cue, LoopStatus, QuantizeStep, TrackInfo } from '../../../core/models/backend';

/** Seconds of real time shown in the scrolling view (and the phase strip) at the waveforms'
 * `zoom`: 10 at their own, √2 times fewer a step in. */
function zoomSpanS(zoom: number): number {
  return 10 / Math.SQRT2 ** zoom;
}
/** A press moving less than this (CSS px) has not moved: on the scrolling view, it does nothing. */
const CLICK_PX = 3;
/** The hand's positions go to the engine at most this often (ms), with the time the
 * pointer was there: the engine replays the hand's path from those times. */
const HAND_EVERY_MS = 4;
/** A slide of the edge moves the track this share of the waveform slid over: lining up beats
 * is fine work. */
const EDGE_SHARE = 0.2;
/** A press held still this long (ms) puts the hand on the record. */
const HOLD_MS = 280;
/** The beats each step of the quantize divides the beat in. */
const STEP_BEATS: Record<QuantizeStep, number> = {
  beat: 1,
  half: 0.5,
  quarter: 0.25,
  eighth: 0.125,
};
/** The shortest a loop is shown while an edge of it is moved by hand (s); the backend keeps
 * it a step long. */
const SHORTEST_LOOP_S = 0.01;

/** A cue or an edge of the loop taken by its handle on the scrolling view, and moved along it. */
interface Moving {
  pointer: number;
  deck: number;
  handle: Handle;
  /** Where it is shown (s of the track): where it goes once let go. */
  atS: number;
  startX: number;
  moved: boolean;
  /** Let go: what it was moved to is on its way to the backend. */
  letGo: boolean;
}

/** What the views show of the track on the deck. */
interface Scene extends Loaded {
  track: TrackInfo;
  waveform: Waveform | null;
  stems: StemWave | null;
  heard: readonly number[];
  overlay: WaveformOverlay;
  position: number;
  /** Seconds of the track across the scrolling view. */
  span: number;
  durationS: number;
}

/** A press on a waveform, from where it started. */
interface Drag {
  /** The finger or button that pressed: another one does nothing meanwhile. */
  pointer: number;
  /** The deck pressed: the one let go, even once the waveform shows another. */
  deck: number;
  view: 'zoom' | 'overview';
  startX: number;
  /** The track position when the press started (s). */
  startS: number;
  moved: boolean;
  /** When the hand's position last went out (event time, ms). */
  sentAt: number;
  /** A press on the scrolling view: it slides the edge of the jog, or holds the record. */
  jog: boolean;
  /** What the press does: slides the edge, or holds the record (still a moment, then moved);
   * `null` until it is known. */
  touch: 'edge' | 'hand' | null;
  /** Where the edge was last turned from (CSS px). */
  lastX: number;
  /** The hand is on the record: it lets go with the press. */
  held: boolean;
  /** Where the press puts the track, for a hand on the record or the edge of a stopped one:
   * drawn there at once, at the screen's rate, rather than where the engine last said. */
  shownS: number | null;
}

/**
 * Scrolling waveform around the playhead plus an overview of the whole track. Drawn on
 * every animation frame from the extrapolated position, outside change detection.
 * On the scrolling view only a slide acts, never a press that stays still: slid at once, it
 * nudges the track as the edge of a jog (not while SYNC locks it); held still a moment and then
 * slid, it moves the track like a record. A press on the overview jumps there and moves the track like a record at
 * once: the deck plays through the hand's motion, as a record scratched (the engine jumps after
 * a hand too fast to play, as along the overview of a whole track). Not on a deck playing in
 * SYNC: a slip of the hand there would throw it out of its mix. A press on a cue's flag, a mark's
 * or a tab of the loop's edge moves it along the scrolling view instead, on the quantize's steps
 * if it is on, put there once let go.
 */
@Component({
  selector: 'app-deck-waveform',
  templateUrl: './deck-waveform.html',
  styleUrl: './deck-waveform.scss',
  host: {
    '[class.compact]': 'compact()',
    '[class.upward]': 'upward()',
    '[class.zoom-only]': "part() === 'zoom'",
    '[class.overview-only]': "part() === 'overview'",
  },
  imports: [TPipe],
})
export class DeckWaveform {
  readonly deck = input.required<number>();
  /** Half the height, for four decks. */
  readonly compact = input(false, { transform: booleanAttribute });
  /** The scrolling view at the bottom, over the deck under it: their beats face each other. */
  readonly upward = input(false, { transform: booleanAttribute });
  /** Both views of the deck, or only one of them (the decks screen sets them apart). */
  readonly part = input<'both' | 'zoom' | 'overview'>('both');

  private readonly engine = inject(EngineService);
  private readonly preferences = inject(PreferencesService);
  private readonly zoomCanvas = viewChild<ElementRef<HTMLCanvasElement>>('zoom');
  private readonly overviewCanvas = viewChild<ElementRef<HTMLCanvasElement>>('overview');
  private readonly lanesCanvas = viewChild<ElementRef<HTMLCanvasElement>>('lanes');
  private readonly painter = new WaveformPainter();
  protected readonly track = computed(() => this.engine.tracks()[this.deck()]);
  /** In passthrough, the inputs the deck plays instead of its track (`3-4`): its own pair, or
   * that of the deck it is layered over on a device without a pair for each deck. */
  protected readonly through = computed(() => {
    const { passthrough, input } = this.engine.decks()[this.deck()];
    return passthrough && input !== null ? `${input + 1}-${input + 2}` : null;
  });
  /** How strongly each part of the separated track shows along it, once it is all
   * separated. */
  private readonly stemActivity = inject(StemActivityService);
  protected readonly activity = computed(() => this.stemActivity.of(this.deck()));
  /** The parts of the separated track as the waveforms draw them: their levels. */
  private readonly stemWaves = inject(StemWaveService);
  private readonly stemWave = computed<StemWave | null>(
    () => {
      const wave = this.stemWaves.of(this.deck());
      return wave && { rows: wave.parts, covered: wave.covered, revision: wave.revision };
    },
    { equal: sameStemWave },
  );
  /** Which of its parts are heard, in the order of its rows. */
  private readonly stemsHeard = computed(
    () => {
      const knobs = this.engine.deckStatus(this.deck())?.stems ?? [];
      return partsOfLanes(this.stemWave()?.rows.length ?? 0).map(
        (part) => knobs.find((knob) => knob.part === part)?.on !== false,
      );
    },
    { equal: sameItems },
  );
  private readonly fade = new StemFade();
  protected readonly lanesTitle = computed(() =>
    this.activity()?.parts.length === 4
      ? t('Vocals, drums, bass and melody along the track')
      : t('Vocals and instrumental along the track'),
  );
  private drag: Drag | null = null;
  private moving: Moving | null = null;
  /** The pointer is over a handle: it can be taken. */
  protected readonly overHandle = signal(false);
  /** A finger, until it has been still long enough to hold the record. */
  private holding: ReturnType<typeof setTimeout> | null = null;
  private readonly load = new WaveLoad<Scene>();
  private readonly showing = new Showing();
  private readonly redraw = () => this.draw();

  constructor() {
    everyFrame(this.redraw);
    inject(DestroyRef).onDestroy(() => {
      this.cancel();
      for (const canvas of [this.zoomCanvas(), this.overviewCanvas()]) {
        if (canvas) forgetCanvas(canvas.nativeElement);
      }
    });
    // another deck shown: the press on the one before ends
    effect(() => {
      this.deck();
      this.load.settle();
      untracked(() => this.cancel());
    });
    // the lanes' canvas comes and goes with the stems
    effect((onCleanup) => {
      const lanes = this.lanesCanvas()?.nativeElement;
      if (lanes) onCleanup(() => forgetCanvas(lanes));
    });
  }

  press(event: PointerEvent, view: Drag['view']) {
    if (!this.track() || event.button !== 0 || this.drag || this.moving) return;
    const handle = view === 'zoom' ? this.handleAt(event) : null;
    if (handle) {
      (event.currentTarget as HTMLElement).setPointerCapture(event.pointerId);
      const atS = this.handleS(handle) ?? this.zoomTime(event);
      const startX = event.clientX;
      this.moving = {
        pointer: event.pointerId,
        deck: this.deck(),
        handle,
        atS,
        startX,
        moved: false,
        letGo: false,
      };
      return;
    }
    const status = this.engine.deckStatus(this.deck());
    // playing in SYNC, it stays in its mix
    if (view === 'overview' && status?.playing && status.sync.state === 'locked') return;
    // a record holding the deck in place keeps the track where it is: the backend says so
    if (!status?.canMove) {
      const at =
        view === 'overview' ? this.overviewTime(event) : this.engine.livePosition(this.deck());
      this.engine.seek(this.deck(), at ?? 0);
      return;
    }
    (event.currentTarget as HTMLElement).setPointerCapture(event.pointerId);
    let startS = this.engine.livePosition(this.deck()) ?? 0;
    if (view === 'overview') {
      startS = this.overviewTime(event);
      this.engine.seek(this.deck(), startS);
    }
    const jog = view === 'zoom';
    this.drag = {
      pointer: event.pointerId,
      deck: this.deck(),
      view,
      startX: event.clientX,
      startS,
      moved: false,
      sentAt: event.timeStamp,
      jog,
      touch: null,
      lastX: event.clientX,
      held: !jog,
      shownS: null,
    };
    if (jog) {
      // held still, it takes the record; slid at once, it turns the edge
      this.holding = setTimeout(() => this.holdRecord(), HOLD_MS);
      return;
    }
    this.engine.hand(this.deck(), startS, event.timeStamp); // the hand on the record holds it
  }

  move(event: PointerEvent) {
    const moving = this.moving;
    if (moving?.pointer === event.pointerId && !moving.letGo) {
      moving.moved ||= Math.abs(event.clientX - moving.startX) > CLICK_PX;
      if (moving.moved) moving.atS = this.snapped(moving.handle, this.zoomTime(event));
      return;
    }
    const drag = this.drag;
    if (drag === null && event.pointerType === 'mouse') {
      this.overHandle.set(this.handleAt(event) !== null);
      return;
    }
    if (drag?.pointer !== event.pointerId) return;
    drag.moved ||= Math.abs(event.clientX - drag.startX) > CLICK_PX;
    if (drag.jog && drag.moved && drag.touch === null) {
      this.stopHolding();
      drag.touch = 'edge';
    }
    // locked to the leader, a nudge would only be pulled back into phase
    if (drag.touch === 'edge' && this.engine.deckStatus(this.deck())?.sync.state === 'locked')
      return;
    if (drag.touch === 'edge') {
      this.turnEdge(drag, event);
      return;
    }
    if (drag.jog && drag.touch === null) return;
    if (!drag.moved) return;
    if (!drag.held) {
      this.takeRecord(drag, event);
      return;
    }
    const width = (event.currentTarget as HTMLElement).getBoundingClientRect().width;
    const at =
      drag.view === 'overview'
        ? this.overviewTime(event)
        : drag.startS - ((event.clientX - drag.startX) / width) * this.zoomSpan();
    this.show(drag, at);
    if (event.timeStamp - drag.sentAt < HAND_EVERY_MS) return;
    drag.sentAt = event.timeStamp;
    this.engine.hand(this.deck(), at, event.timeStamp);
  }

  release(event: PointerEvent) {
    if (this.moving?.pointer === event.pointerId) this.put(this.moving);
    if (this.drag?.pointer === event.pointerId) this.cancel();
  }

  /** The press taken by the system (a scroll, a gesture) or its capture lost. */
  cancelled(event: PointerEvent) {
    if (this.moving?.pointer === event.pointerId && !this.moving.letGo) this.moving = null;
    if (this.drag?.pointer === event.pointerId) this.cancel();
  }

  /** What was moved put where it was let go, shown there until the backend has it. */
  private async put(moving: Moving) {
    moving.letGo = true;
    if (moving.moved) {
      const { deck, handle, atS } = moving;
      await ('cue' in handle
        ? this.engine.dragCue(deck, handle.cue, atS)
        : this.engine.dragLoopEdge(deck, handle.edge, atS));
    }
    if (this.moving === moving) this.moving = null;
  }

  /** The handle under the press, on the scrolling view. */
  private handleAt(event: PointerEvent): Handle | null {
    const track = this.track();
    if (!track) return null;
    const rect = (event.currentTarget as HTMLElement).getBoundingClientRect();
    const spanS = this.zoomSpan();
    const fromS = (this.engine.livePosition(this.deck()) ?? 0) - spanS / 2;
    const loop = this.engine.deckStatus(this.deck())?.looping ?? null;
    const { width, height } = rect;
    const view = { fromS, spanS, width, height };
    return handleAt(track.cues, loop, event.clientX - rect.left, event.clientY - rect.top, view);
  }

  /** Where `handle` is now. */
  private handleS(handle: Handle): number | null {
    if ('cue' in handle) {
      return this.track()?.cues.find((c) => sameSlot(c.slot, handle.cue))?.positionS ?? null;
    }
    const loop = this.engine.deckStatus(this.deck())?.looping;
    return (handle.edge === 'in' ? loop?.startS : loop?.endS) ?? null;
  }

  /** The time under the press on the scrolling view. */
  private zoomTime(event: PointerEvent): number {
    const rect = (event.currentTarget as HTMLElement).getBoundingClientRect();
    const share = (event.clientX - rect.left) / rect.width - 0.5;
    return Math.max((this.engine.livePosition(this.deck()) ?? 0) + share * this.zoomSpan(), 0);
  }

  /** `seconds` where `handle` lands with quantize: a cue on the nearest beat, an edge of the
   * loop on the nearest of its steps, as the backend puts them. */
  private snapped(handle: Handle, seconds: number): number {
    const tempo = this.track()?.tempo;
    if (!tempo) return seconds;
    const { quantize, quantizeStep } = this.preferences.dj();
    if (!quantize) return seconds;
    const step = 'cue' in handle ? 1 : STEP_BEATS[quantizeStep];
    return timeOf(tempo, Math.round(beatsAt(tempo, seconds) / step) * step);
  }

  /** The cues and the loop as the hand shows them while it moves one. */
  private moved(cues: Cue[], loop: LoopStatus | null): { cues: Cue[]; loop: LoopStatus | null } {
    const moving = this.moving;
    if (!moving?.moved || moving.deck !== this.deck()) return { cues, loop };
    const { handle, atS } = moving;
    if ('cue' in handle) {
      const shown = cues.map((c) => (sameSlot(c.slot, handle.cue) ? { ...c, positionS: atS } : c));
      return { cues: shown, loop };
    }
    if (loop?.startS == null || loop.endS == null) return { cues, loop };
    return {
      cues,
      loop:
        handle.edge === 'in'
          ? { ...loop, startS: Math.min(atS, loop.endS - SHORTEST_LOOP_S) }
          : { ...loop, endS: Math.max(atS, loop.startS + SHORTEST_LOOP_S) },
    };
  }

  /** The hand off the track: play goes on as before. */
  private cancel() {
    const drag = this.drag;
    if (!drag) return;
    this.stopHolding();
    this.drag = null;
    this.engine.showHeld(drag.deck, null);
    if (drag.held) this.engine.hand(drag.deck, null);
  }

  /** The track shown at `positionS` while the hand moves it, by the phase strip too. */
  private show(drag: Drag, positionS: number) {
    drag.shownS = positionS;
    this.engine.showHeld(drag.deck, positionS);
  }

  /** The press has stayed still: once it moves, it takes the record. */
  private holdRecord() {
    this.holding = null;
    const drag = this.drag;
    if (drag?.touch === null) drag.touch = 'hand';
  }

  /** The hand on the record where it is now, moving it from where the press is. */
  private takeRecord(drag: Drag, event: PointerEvent) {
    drag.held = true;
    drag.startS = this.engine.livePosition(this.deck()) ?? drag.startS;
    drag.startX = event.clientX;
    drag.sentAt = event.timeStamp;
    this.show(drag, drag.startS);
    this.engine.hand(this.deck(), drag.startS, event.timeStamp);
  }

  private stopHolding() {
    if (this.holding !== null) clearTimeout(this.holding);
    this.holding = null;
  }

  /** The press slides the edge of the jog, a share of the way it slides: a playing track
   * pushed or held back for a moment, a stopped one moved. */
  private turnEdge(drag: Drag, event: PointerEvent) {
    const width = (event.currentTarget as HTMLElement).getBoundingClientRect().width;
    const seconds = -((event.clientX - drag.lastX) / width) * this.zoomSpan() * EDGE_SHARE;
    drag.lastX = event.clientX;
    if (seconds === 0) return;
    // a stopped track moves by what the edge turns; a playing one is only pushed or held back
    if (!this.engine.deckStatus(this.deck())?.playing) {
      const from = drag.shownS ?? this.engine.livePosition(this.deck()) ?? 0;
      this.show(drag, Math.min(Math.max(from + seconds, 0), this.track()?.durationS ?? 0));
    }
    this.engine.jog(this.deck(), seconds, event.timeStamp);
  }

  private overviewTime(event: PointerEvent): number {
    const rect = (event.currentTarget as HTMLElement).getBoundingClientRect();
    const share = Math.min(Math.max((event.clientX - rect.left) / rect.width, 0), 1);
    return share * (this.track()?.durationS ?? 0);
  }

  /** Seconds of real time shown in the scrolling view, the same on every deck. */
  private realSpan(): number {
    return zoomSpanS(this.preferences.ui().waveformZoom);
  }

  /** Seconds of the track shown in the scrolling view: as much real time on every deck, so
   * that beatmatched decks show their beats at the same spacing. */
  private zoomSpan(): number {
    return this.realSpan() * (this.engine.deckStatus(this.deck())?.rate ?? 1);
  }

  private draw() {
    const track = this.track();
    const zoomCanvas = this.zoomCanvas()?.nativeElement;
    const overviewCanvas = this.overviewCanvas()?.nativeElement;
    const zoom = zoomCanvas ? this.fit(zoomCanvas) : null;
    const overview = overviewCanvas ? this.fit(overviewCanvas) : null;
    const lanesCanvas = this.lanesCanvas()?.nativeElement;
    const lanes = lanesCanvas ? this.fit(lanesCanvas) : null;
    const activity = this.activity();
    const stems = this.stemWave();
    const heard = this.fade.follow(this.stemsHeard());
    const [wantsZoom, wantsOverview] = [this.part() !== 'overview', this.part() !== 'zoom'];
    if ((wantsZoom && !zoom) || (wantsOverview && !overview)) {
      // hidden, its canvases emptied: drawn again once shown, however still the deck
      this.showing.forget();
      this.load.settle();
      return;
    }
    const { scene, height } = this.load.follow(track && this.scene(track, stems, heard));
    if (!scene) {
      if (zoom) zoom.ctx.clearRect(0, 0, zoom.size.width, zoom.size.height);
      if (overview) overview.ctx.clearRect(0, 0, overview.size.width, overview.size.height);
      this.showing.forget();
      return;
    }
    const { position, span, durationS, overlay } = scene;
    const { loop } = overlay;
    this.showing
      .start()
      .with(palette())
      .with(scene.track)
      .with(scene.waveform)
      .with(height)
      .with(zoom ? position : null)
      .with(zoom ? span : null)
      .with(overview ? playedStep(position, durationS, overview.size.width) : null)
      .with(lanes ? playedStep(position, durationS, lanes.size.width) : null)
      .with(loop?.active)
      .with(loop?.loopInS)
      .with(loop?.startS)
      .with(loop?.endS)
      .with(loop?.adjusted)
      .with(overlay.cues)
      .with(zoom?.size.width)
      .with(zoom?.size.height)
      .with(overview?.size.width)
      .with(overview?.size.height)
      .with(activity)
      .with(scene.stems)
      .with(scene.heard)
      .with(lanes?.size.width)
      .with(lanes?.size.height);
    if (!this.showing.isNew()) return;
    if (zoom) {
      this.painter.drawZoomed(
        zoom.ctx,
        scene.waveform,
        scene.stems,
        scene.heard,
        overlay,
        position,
        span,
        this.realSpan(),
        zoom.size,
        height,
      );
    }
    if (overview) {
      this.painter.drawOverview(
        overview.ctx,
        scene.waveform,
        scene.stems,
        scene.heard,
        overlay,
        position,
        durationS,
        overview.size,
        height,
      );
    }
    if (lanes && activity) {
      this.painter.drawStemLanes(lanes.ctx, activity, position, durationS, lanes.size);
    }
  }

  /** `track` as the deck plays it now. */
  private scene(track: TrackInfo, stems: StemWave | null, heard: readonly number[]): Scene {
    const deck = this.deck();
    const looping = this.engine.deckStatus(deck)?.looping ?? null;
    const { cues, loop } = this.moved(track.cues, looping);
    return {
      loadId: track.loadId,
      track,
      waveform: this.engine.waveforms()[deck],
      stems,
      heard,
      overlay: { tempo: track.tempo, cues, loop },
      position: this.drag?.shownS ?? this.engine.livePosition(deck) ?? 0,
      span: this.zoomSpan(),
      durationS: track.durationS,
    };
  }

  /** The canvas at its size in device pixels, and its context; nothing until it is laid out. */
  private fit(canvas: HTMLCanvasElement) {
    const { width, height } = fitToDevicePixels(canvas, this.redraw);
    const ctx = canvas.getContext('2d');
    const laidOut = width > 0 && height > 0;
    return ctx && laidOut
      ? { ctx, size: { width, height, ratio: window.devicePixelRatio || 1 } }
      : null;
  }
}

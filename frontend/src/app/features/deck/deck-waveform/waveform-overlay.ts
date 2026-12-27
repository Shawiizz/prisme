import { Palette } from '../../../shared/palette';
import { hexColor } from '../../../shared/track-colors';
import { beatsAt, bpmAt, timeOf } from '../../../core/beat-grid';
import type { Cue, GridLines, LoopStatus, Mark, Tempo } from '../../../core/models/backend';
import { hotOf, markOf, startsPart } from '../../../core/cues';
import { FLAG, LOOP_TAB, MARK_FLAG } from './waveform-handles';

/** A window on the track: `fromS` to `fromS + spanS` across `width` device pixels. */
export interface View {
  fromS: number;
  spanS: number;
  width: number;
  height: number;
  /** Device pixels per CSS pixel. */
  ratio: number;
}

/** Share of the half height the loudest slices reach in the scrolling view: the rest holds the
 * beat grid's ticks and markers. */
export const HEADROOM = 0.88;
/** The beat grid in each width the DJ may choose. In CSS pixels: `line`, a bar's line and a beat's
 * ticks at the edges (a device pixel at least), twice a beat's line through the waveform; `tall`
 * those ticks (`edge` at most, a share of the room the waveform leaves them); `digits` a bar's
 * number and `room` the least it takes. As opacities: `beat`, a beat's line, `tick` and `bar`. */
const GRID: Record<
  GridLines,
  Record<'line' | 'tall' | 'edge' | 'digits' | 'room' | 'beat' | 'tick' | 'bar', number>
> = {
  thin: { line: 0.5, tall: 4, edge: 0.5, digits: 9, room: 30, beat: 0.14, tick: 0.6, bar: 0.5 },
  medium: {
    line: 0.75,
    tall: 5,
    edge: 0.75,
    digits: 10,
    room: 33,
    beat: 0.25,
    tick: 0.8,
    bar: 0.75,
  },
  thick: { line: 1.8, tall: 7, edge: 1, digits: 11, room: 36, beat: 0.3, tick: 0.85, bar: 0.85 },
};
/** Bars numbered every 1, 2, 4… bars, as many as the numbers leave room for: from 4 bars on,
 * the numbers fall on the phrases' first bars. */
const NUMBERED_EVERY = [1, 2, 4, 8, 16, 32, 64];
/** Height of the band along the foot that spans an intro or an outro, and along the top that
 * spans a saved loop (CSS px). */
const BAND = 3;
/** Opacity of the line of a mark through the waveform. */
const MARK_LINE = 0.55;

/** The number of the bar of beat `n` of a grid (beat 0 starting bar 1): before bar 1, bar -1
 * and on, as a DJ counts down to the first. */
export function barNumber(n: number, beatsPerBar: number): number {
  const bar = Math.floor(n / beatsPerBar);
  return bar >= 0 ? bar + 1 : bar;
}

/** What is drawn over the audio of a waveform, in both views: the beat grid, the loop, the
 * cues, the intro and the outro, the rolls' edges and the playhead. */
export class OverlayPainter {
  /** The colour of each tag of a cue, written once. */
  private readonly cueColors = new Map<number, string>();

  constructor(private readonly palette: Palette) {}

  /** Before the track and after it, outlined arrows pointing to it: they scroll by as the
   * silence there plays (a record's lead-in), brightest at the playhead and fading towards the
   * edges, so that their flow reads even where they all look alike. */
  drawRolls(ctx: CanvasRenderingContext2D, durationS: number | null, view: View) {
    const r = view.ratio;
    const width = 6 * r;
    const step = 16 * r;
    const mid = view.height / 2;
    const half = 5 * r;
    const centre = view.width / 2;
    ctx.strokeStyle = this.palette.text3;
    ctx.lineWidth = r;
    const arrow = (tip: number, toTheRight: boolean) => {
      const base = toTheRight ? tip - width : tip + width;
      ctx.globalAlpha = Math.max(1 - (Math.abs(tip - centre) / centre) ** 1.5, 0.08);
      ctx.beginPath();
      ctx.moveTo(tip, mid);
      ctx.lineTo(base, mid - half);
      ctx.lineTo(base, mid + half);
      ctx.closePath();
      ctx.stroke();
    };
    let tip = xOf(0, view) - 4 * r;
    if (tip > view.width) tip -= Math.floor((tip - view.width) / step) * step;
    for (; tip > 0; tip -= step) arrow(tip, true);
    if (durationS !== null) {
      tip = xOf(durationS, view) + 4 * r;
      if (tip < 0) tip += Math.floor(-tip / step) * step;
      for (; tip < view.width; tip += step) arrow(tip, false);
    }
    ctx.globalAlpha = 1;
  }

  /** As on a CDJ's screen, read at a glance on a small screen too: on each beat a tick at the top
   * and bottom edges, joined by a thin faint line; on the first beat of each bar a line as wide as
   * the ticks in the bar colour, pointed at from both edges, and its number beside the top one.
   * Only along the track, once its length is known. */
  drawBeatGrid(ctx: CanvasRenderingContext2D, tempo: Tempo, durationS: number | null, view: View) {
    const first = Math.ceil(beatsAt(tempo, Math.max(view.fromS, 0)));
    const toS = Math.min(view.fromS + view.spanS, durationS ?? Infinity);
    const last = Math.floor(beatsAt(tempo, toS));
    if (last < first) return;
    const grid = GRID[this.palette.gridLines];
    const r = view.ratio;
    const line = Math.max(Math.round(grid.line * r), 1);
    const thin = Math.max(Math.round((grid.line * r) / 2), 1);
    const left = (n: number, wide = line) => Math.round(xOf(timeOf(tempo, n), view) - wide / 2);
    const h = view.height;
    const tall = Math.min(grid.tall * r, grid.edge * (1 - HEADROOM) * h);
    ctx.fillStyle = this.palette.text;
    const bar = tempo.beatsPerBar;
    const onBar = (n: number) => ((n % bar) + bar) % bar === 0;
    const firstBar = first + ((bar - (((first % bar) + bar) % bar)) % bar);
    for (let n = first; n <= last; n++) {
      if (onBar(n)) continue;
      const x = left(n);
      ctx.globalAlpha = grid.beat;
      ctx.fillRect(left(n, thin), tall, thin, h - 2 * tall);
      ctx.globalAlpha = grid.tick;
      ctx.fillRect(x, 0, line, tall);
      ctx.fillRect(x, h - tall, line, tall);
    }
    ctx.fillStyle = this.palette.bar;
    ctx.globalAlpha = grid.bar;
    for (let n = firstBar; n <= last; n += bar) ctx.fillRect(left(n), 0, line, h);
    ctx.globalAlpha = 1;
    const half = 0.8 * tall;
    ctx.beginPath();
    for (let n = firstBar; n <= last; n += bar) {
      const mid = left(n) + line / 2;
      ctx.moveTo(mid - half, 0);
      ctx.lineTo(mid + half, 0);
      ctx.lineTo(mid, tall);
      ctx.closePath();
      ctx.moveTo(mid - half, h);
      ctx.lineTo(mid + half, h);
      ctx.lineTo(mid, h - tall);
      ctx.closePath();
    }
    ctx.fill();
    this.drawBarNumbers(ctx, tempo, firstBar, last, left, view);
    this.drawPins(ctx, tempo, tall, view);
  }

  /** Each pin of a grid whose tempo changes: a dot on its beat's line, above the ticks at the
   * foot. */
  private drawPins(ctx: CanvasRenderingContext2D, tempo: Tempo, tall: number, view: View) {
    if (tempo.anchors.length === 0) return;
    const radius = 2.5 * view.ratio;
    const y = view.height - tall - radius - view.ratio;
    ctx.fillStyle = this.palette.light;
    ctx.beginPath();
    for (const pin of tempo.anchors) {
      const x = xOf(pin.timeS, view);
      if (x < -radius || x > view.width + radius) continue;
      ctx.moveTo(x + radius, y);
      ctx.arc(x, y, radius, 0, 2 * Math.PI);
    }
    ctx.fill();
  }

  /** Each numbered bar's number, right of its line at the top. */
  private drawBarNumbers(
    ctx: CanvasRenderingContext2D,
    tempo: Tempo,
    firstBar: number,
    last: number,
    left: (n: number) => number,
    view: View,
  ) {
    const r = view.ratio;
    const bar = tempo.beatsPerBar;
    const bpm = bpmAt(tempo, view.fromS + view.spanS / 2);
    const barPx = (bar * 60 * view.width) / bpm / view.spanS;
    const { tall, digits, room } = GRID[this.palette.gridLines];
    const every = NUMBERED_EVERY.find((e) => e * barPx >= room * r);
    if (every === undefined) return;
    ctx.font = `600 ${digits * r}px ${this.palette.mono}`;
    ctx.textBaseline = 'top';
    ctx.fillStyle = this.palette.bar;
    for (let n = firstBar; n <= last; n += bar) {
      const number = barNumber(n, bar);
      // the phrases' first bars: 1, 5, 9… or -4, -8… counting down before bar 1
      const at = number > 0 ? number - 1 : -number;
      if (at % every !== 0) continue;
      // clear of the bar's pointer
      ctx.fillText(`${number}`, left(n) + (tall + 2) * r, 2 * r);
    }
  }

  /** A band of light between two lines; a stored loop as two dim lines. */
  drawLoop(ctx: CanvasRenderingContext2D, loop: LoopStatus | null, view: View) {
    const line = view.ratio;
    if (loop?.loopInS != null) {
      ctx.fillStyle = this.palette.light;
      ctx.fillRect(Math.round(xOf(loop.loopInS, view)), 0, line, view.height);
    }
    if (loop?.startS == null || loop.endS == null) return;
    const x0 = Math.round(xOf(loop.startS, view));
    const x1 = Math.round(xOf(loop.endS, view));
    if (loop.active) {
      ctx.fillStyle = this.palette.veil;
      ctx.fillRect(x0, 0, x1 - x0, view.height);
    }
    ctx.fillStyle = loop.active ? this.palette.light : this.palette.text3;
    ctx.fillRect(x0, 0, line, view.height);
    ctx.fillRect(x1 - line, 0, line, view.height);
  }

  /** A tab inside each edge of the stored loop, under the cues' flags, to take it by: over the
   * audio and the grid, which would hide it. The edge a jog wheel moves is a bar all along. */
  drawLoopTabs(ctx: CanvasRenderingContext2D, loop: LoopStatus | null, view: View) {
    if (loop?.startS == null || loop.endS == null) return;
    const r = view.ratio;
    const [top, width, height] = [LOOP_TAB.top * r, LOOP_TAB.width * r, LOOP_TAB.height * r];
    ctx.fillStyle = loop.active ? this.palette.light : this.palette.text3;
    const [inAt, outAt] = [loop.startS, loop.endS].map((at) => Math.round(xOf(at, view)));
    ctx.fillRect(inAt, top, width, height);
    ctx.fillRect(outAt - width, top, width, height);
    if (loop.adjusted === 'in') ctx.fillRect(inAt, 0, width, view.height);
    if (loop.adjusted === 'out') ctx.fillRect(outAt - width, 0, width, view.height);
  }

  /** A line per cue in its tag colour, a saved loop's length along the top; with `flags`, a
   * numbered flag at the top. The marks of the intro and the outro aside (`drawMarks`). */
  drawCues(ctx: CanvasRenderingContext2D, cues: Cue[], view: View, flags: boolean) {
    const r = view.ratio;
    ctx.font = `600 ${10 * r}px ${this.palette.mono}`;
    ctx.textBaseline = 'middle';
    for (const cue of cues) {
      if (markOf(cue) !== null) continue;
      const x = Math.round(xOf(cue.positionS, view));
      const end =
        cue.loopLengthS === null ? x : Math.round(xOf(cue.positionS + cue.loopLengthS, view));
      if (end < -FLAG.width * r || x > view.width) continue;
      const hot = hotOf(cue);
      ctx.fillStyle = hot === null ? this.palette.light : this.cueColor(cue.color);
      ctx.fillRect(x, 0, r, flags ? view.height : 5 * r);
      if (end > x) ctx.fillRect(x, 0, end - x, BAND * r);
      if (flags) {
        ctx.fillRect(x, 0, FLAG.width * r, FLAG.height * r);
        ctx.fillStyle = hot === null ? this.palette.onLight : this.palette.onTag;
        ctx.fillText(hot === null ? 'C' : `${hot + 1}`, x + 3.5 * r, 7 * r);
      }
    }
  }

  /** The intro and the outro, each a band along the foot from where it starts to where it
   * ends (an intro marked only where it ends starts with the track; an outro marked only where
   * it starts ends with it), and each mark a line; with `flags`, the mark's name at the foot,
   * inside its part. */
  drawMarks(
    ctx: CanvasRenderingContext2D,
    cues: Cue[],
    durationS: number | null,
    view: View,
    flags: boolean,
  ) {
    const r = view.ratio;
    const at = (mark: Mark) => cues.find((c) => markOf(c) === mark)?.positionS ?? null;
    const [introStart, introEnd] = [at('introStart'), at('introEnd')];
    const [outroStart, outroEnd] = [at('outroStart'), at('outroEnd')];
    const band = BAND * r;
    ctx.fillStyle = this.palette.text2;
    const span = (from: number, to: number) => {
      const x0 = Math.round(xOf(from, view));
      const x1 = Math.round(xOf(to, view));
      if (x1 > x0) ctx.fillRect(x0, view.height - band, x1 - x0, band);
    };
    const outroTo = outroEnd ?? durationS;
    if (introEnd !== null) span(introStart ?? 0, introEnd);
    if (outroStart !== null && outroTo !== null) span(outroStart, outroTo);
    ctx.font = `600 ${9 * r}px ${this.palette.mono}`;
    ctx.textBaseline = 'middle';
    for (const cue of cues) {
      const mark = markOf(cue);
      if (mark === null) continue;
      const x = Math.round(xOf(cue.positionS, view));
      const flag = MARK_FLAG.width * r;
      if (x < -flag || x > view.width + flag) continue;
      ctx.fillStyle = this.palette.text2;
      ctx.globalAlpha = MARK_LINE;
      ctx.fillRect(x, 0, r, view.height);
      ctx.globalAlpha = 1;
      if (!flags) continue;
      const left = startsPart(mark) ? x : x - flag;
      const top = view.height - MARK_FLAG.height * r;
      ctx.fillRect(left, top, flag, MARK_FLAG.height * r);
      ctx.fillStyle = this.palette.onLight;
      ctx.textAlign = 'center';
      ctx.fillText(mark.startsWith('intro') ? 'INTRO' : 'OUTRO', left + flag / 2, top + 7 * r);
      ctx.textAlign = 'start';
    }
  }

  private cueColor(color: number): string {
    let written = this.cueColors.get(color);
    if (written === undefined) {
      written = hexColor(color);
      this.cueColors.set(color, written);
    }
    return written;
  }

  /** The only white line of the screen, dispersed on its edges like light through a prism. */
  drawPlayhead(ctx: CanvasRenderingContext2D, x: number, view: View) {
    const r = view.ratio;
    ctx.globalAlpha = 0.75;
    ctx.fillStyle = this.palette.low;
    ctx.fillRect(x - 2 * r, 0, r, view.height);
    ctx.globalAlpha = 0.85;
    ctx.fillStyle = this.palette.high;
    ctx.fillRect(x + r, 0, r, view.height);
    ctx.globalAlpha = 1;
    ctx.fillStyle = this.palette.light;
    ctx.fillRect(x - r, 0, 2 * r, view.height);
  }
}

/** Where `seconds` of the track falls across `view` (device pixels). */
export function xOf(seconds: number, view: View): number {
  return ((seconds - view.fromS) / view.spanS) * view.width;
}

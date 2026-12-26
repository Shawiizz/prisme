import { OVERVIEW_POINTS } from '../../../core/services/overview.service';
import { Waveform } from '../../../core/models/engine';
import type { StemRows } from '../../../core/services/deck-stem-rows';
import { palette } from '../../../shared/palette';
import { OVERVIEW_PEAK } from '../../../shared/wave-bands';
import { Silhouettes } from '../../../shared/wave-blend';
import type { StemWave } from '../../../shared/wave-stems';
import { HEADROOM, OverlayPainter, View, xOf } from './waveform-overlay';
import type { Cue, LoopStatus, Tempo } from '../../../core/models/backend';

/** What is drawn over the waveform. */
export interface WaveformOverlay {
  tempo: Tempo | null;
  cues: Cue[];
  loop: LoopStatus | null;
}

/** Opacity of what has played, in the scrolling view and in the overview. */
const PLAYED = 0.45;
const PLAYED_OVERVIEW = 0.35;
/** Width of the tiles the scrolling view's audio is drawn in once (device pixels). */
const TILE_PX = 1024;
/** The columns drawn beyond a tile's edges (CSS px), more than the envelopes are smoothed over. */
const EDGE_PAD = 8;

/** A tile of the scrolling view: its picture with the shares `heard` of the parts, made of its
 * silhouettes. */
interface Tile {
  image: OffscreenCanvas;
  silhouettes: Silhouettes;
  heard: readonly number[];
}

/**
 * Draws the waveforms (design/DESIGN.md, Waveform): the envelope the backend made of each slice,
 * its bands in three layers (the bass in blue behind, the mids in orange over it, the highs and
 * the voice in white at the core), or, for a separated track, its parts in the colour of their
 * keys (the whole track's strip stacks them on its bottom edge instead, the bass at the bottom);
 * the beat grid over it, discreet (the bars in red, marked at both edges); cues as flags in
 * their tag colour, the loop as a band of light and the playhead, dispersed on its edges.
 */
export class WaveformPainter {
  private palette = palette();
  private overlay = new OverlayPainter(this.palette);
  /** The overview's audio as it plays and as played, drawn once per waveform and size, and
   * again from its silhouettes as parts are muted. */
  private overview: {
    w: Waveform;
    stems: StemWave | null;
    heard: readonly number[];
    silhouettes: Silhouettes;
    width: number;
    height: number;
    full: OffscreenCanvas;
    played: OffscreenCanvas;
  } | null = null;

  /** The scrolling view's audio in tiles, at its scale with the track at its own tempo:
   * drawn once each (again from their silhouettes as parts are muted), then copied (stretched
   * to the tempo) frame after frame. */
  private tiles: {
    w: Waveform;
    stems: StemWave | null;
    pxPerS: number;
    height: number;
    images: Map<number, Tile>;
  } | null = null;

  /** The stem lanes, drawn again only for other levels or another size. */
  private lanes: {
    activity: StemRows;
    width: number;
    height: number;
    image: OffscreenCanvas;
  } | null = null;

  /** A lane per part of a separated track, the vocals at the top, lit where the part plays;
   * the played part veiled as in the overview. */
  drawStemLanes(
    ctx: CanvasRenderingContext2D,
    activity: StemRows,
    positionS: number,
    durationS: number,
    size: { width: number; height: number; ratio: number },
  ) {
    this.followTheTheme();
    ctx.clearRect(0, 0, size.width, size.height);
    ctx.drawImage(this.lanesImage(activity, size), 0, 0);
    const played = durationS > 0 ? Math.round((positionS / durationS) * size.width) : 0;
    ctx.globalAlpha = 1 - PLAYED_OVERVIEW;
    ctx.fillStyle = this.palette.base;
    ctx.fillRect(0, 0, Math.min(Math.max(played, 0), size.width), size.height);
    ctx.globalAlpha = 1;
  }

  private lanesImage(
    activity: StemRows,
    size: { width: number; height: number; ratio: number },
  ): OffscreenCanvas {
    const cached = this.lanes;
    if (
      cached &&
      cached.activity === activity &&
      cached.width === size.width &&
      cached.height === size.height
    ) {
      return cached.image;
    }
    const image = new OffscreenCanvas(size.width, size.height);
    const ctx = image.getContext('2d')!;
    const { parts, covered } = activity;
    const lane = size.height / parts.length;
    ctx.fillStyle = this.palette.light;
    parts.forEach((levels, i) => {
      const n = levels.length;
      const top = Math.round(i * lane);
      const height = Math.max(1, Math.round((i + 1) * lane) - top - size.ratio);
      for (let x = 0; x < size.width; x++) {
        const first = Math.floor((x / size.width) * n);
        const last = Math.min(Math.max(first + 1, Math.floor(((x + 1) / size.width) * n)), n);
        let shown = 0;
        let read = covered === null;
        for (let k = first; k < last; k++) {
          shown = Math.max(shown, levels[k]);
          read ||= covered?.[k] === 1;
        }
        if (!read) continue;
        ctx.globalAlpha = shown / 255;
        ctx.fillRect(x, top, 1, height);
      }
    });
    ctx.globalAlpha = 1;
    this.lanes = { activity, width: size.width, height: size.height, image };
    return image;
  }

  /** Scrolling view centred on `positionS`, `spanS` of the track wide (`ownSpanS` at its own
   * tempo), of each part of `stems` its share `heard`, the audio at the share `filled` of its
   * height; without a waveform yet, everything but the audio. */
  drawZoomed(
    ctx: CanvasRenderingContext2D,
    w: Waveform | null,
    stems: StemWave | null,
    heard: readonly number[],
    overlay: WaveformOverlay,
    positionS: number,
    spanS: number,
    ownSpanS: number,
    size: { width: number; height: number; ratio: number },
    filled = 1,
  ) {
    this.followTheTheme();
    const view: View = { fromS: positionS - spanS / 2, spanS, ...size };
    ctx.clearRect(0, 0, view.width, view.height);
    this.overlay.drawLoop(ctx, overlay.loop, view);
    if (w) this.drawZoomedAudio(ctx, w, stems, heard, view, view.width / ownSpanS, filled);
    const durationS = w && w.slices / w.slicesPerSecond;
    this.overlay.drawRolls(ctx, durationS, view);
    if (overlay.tempo) this.overlay.drawBeatGrid(ctx, overlay.tempo, durationS, view);
    this.overlay.drawMarks(ctx, overlay.cues, durationS, view, true);
    this.overlay.drawLoopTabs(ctx, overlay.loop, view);
    this.overlay.drawCues(ctx, overlay.cues, view, true);
    this.overlay.drawPlayhead(ctx, Math.round(view.width / 2), view);
  }

  /** Whole track, played part dimmed, with the loop, cue ticks and the position; of each part
   * of `stems` its share `heard`, the audio at the share `filled` of its height. */
  drawOverview(
    ctx: CanvasRenderingContext2D,
    w: Waveform | null,
    stems: StemWave | null,
    heard: readonly number[],
    overlay: WaveformOverlay,
    positionS: number,
    durationS: number,
    size: { width: number; height: number; ratio: number },
    filled = 1,
  ) {
    this.followTheTheme();
    const view: View = { fromS: 0, spanS: durationS, ...size };
    ctx.clearRect(0, 0, view.width, view.height);
    this.overlay.drawLoop(ctx, overlay.loop, view);
    const playedX = durationS > 0 ? (positionS / durationS) * view.width : 0;
    if (w) {
      const { full, played } = this.overviewAudio(w, stems, heard, view);
      const split = Math.min(Math.max(Math.round(playedX), 0), view.width);
      const height = view.height * filled;
      const top = view.height - height;
      if (split > 0) ctx.drawImage(played, 0, 0, split, view.height, 0, top, split, height);
      if (split < view.width) {
        const rest = view.width - split;
        ctx.drawImage(full, split, 0, rest, view.height, split, top, rest, height);
      }
    }
    this.overlay.drawMarks(ctx, overlay.cues, durationS, view, false);
    this.overlay.drawCues(ctx, overlay.cues, view, false);
    ctx.fillStyle = this.palette.light;
    ctx.fillRect(Math.floor(playedX) - view.ratio, 0, 2 * view.ratio, view.height);
  }

  /** The audio from its tiles at `pxPerS`, what has played (left of the playhead) dimmed. A
   * waveform growing keeps the tiles of the slices that no longer change. */
  private drawZoomedAudio(
    ctx: CanvasRenderingContext2D,
    w: Waveform,
    stems: StemWave | null,
    heard: readonly number[],
    view: View,
    pxPerS: number,
    filled: number,
  ) {
    const tileS = TILE_PX / pxPerS;
    const cached = this.tiles;
    const kept =
      cached && cached.pxPerS === pxPerS && cached.height === view.height && cached.stems === stems;
    let tiles = cached!;
    if (!kept || (cached.w !== w && w.height.buffer !== cached.w.height.buffer)) {
      tiles = this.tiles = { w, stems, pxPerS, height: view.height, images: new Map() };
    } else if (cached.w !== w) {
      // the tiles drawn hold the slices before where the waveform drawn last changed, final
      // (and the one before, whose last columns are smoothed with them)
      const stale = Math.floor(cached.w.changedFrom / w.slicesPerSecond / tileS) - 1;
      for (const k of tiles.images.keys()) if (k >= stale) tiles.images.delete(k);
      tiles.w = w;
    }
    const first = Math.max(Math.floor(view.fromS / tileS), 0);
    const last = Math.min(
      Math.floor((view.fromS + view.spanS) / tileS),
      Math.floor(w.slices / w.slicesPerSecond / tileS),
    );
    for (const k of tiles.images.keys()) {
      if (k < first - 1 || k > last + 1) tiles.images.delete(k);
    }
    for (let k = first; k <= last; k++) {
      let tile = tiles.images.get(k);
      if (tile?.heard === heard) continue;
      if (!tile) {
        const over = { ...view, fromS: k * tileS, spanS: tileS, width: TILE_PX };
        const image = new OffscreenCanvas(TILE_PX, view.height);
        tile = { image, silhouettes: this.silhouettes(w, stems, over), heard };
        tiles.images.set(k, tile);
      }
      tile.heard = heard;
      const drawn = tile.image.getContext('2d')!;
      drawn.clearRect(0, 0, TILE_PX, view.height);
      const mid = view.height / 2;
      tile.silhouettes.draw(drawn, this.palette, mid, mid * HEADROOM, heard);
    }
    // whole columns copied, not blended across pixels as they scroll
    ctx.imageSmoothingEnabled = false;
    const playhead = Math.round(view.width / 2);
    const height = view.height * filled;
    const top = (view.height - height) / 2;
    // what has played (left of the playhead) dimmed, then what is to play
    for (let side = 0; side < 2; side++) {
      const from = side === 0 ? 0 : playhead;
      const to = side === 0 ? playhead : view.width;
      ctx.save();
      ctx.beginPath();
      ctx.rect(from, 0, to - from, view.height);
      ctx.clip();
      ctx.globalAlpha = side === 0 ? PLAYED : 1;
      // each tile from its left edge to the next one's, rounded alike: no seam between them
      for (let k = first; k <= last; k++) {
        const x0 = Math.round(xOf(k * tileS, view));
        const x1 = Math.round(xOf((k + 1) * tileS, view));
        ctx.drawImage(tiles.images.get(k)!.image, x0, top, x1 - x0, height);
      }
      ctx.restore();
    }
  }

  /** The bands of the slices under each column of `view` as silhouettes. A few columns more on
   * each side come from the slices beyond, so that the tiles meet in one outline. */
  private silhouettes(w: Waveform, stems: StemWave | null, view: View): Silhouettes {
    const sps = w.slicesPerSecond;
    const slicesPerPx = (view.spanS * sps) / view.width;
    const known = w.height.length;
    const pad = Math.ceil(EDGE_PAD * view.ratio);
    const envelopes = new Silhouettes(view.width, pad, stems, this.palette.style);
    const first = view.fromS * sps;
    for (let x = -pad; x < view.width + pad; x++) {
      const from = Math.max(Math.floor(first + x * slicesPerPx), 0);
      const to = Math.min(
        Math.max(
          Math.floor(first + (x + 1) * slicesPerPx),
          Math.floor(first + x * slicesPerPx) + 1,
        ),
        known,
      );
      for (let i = from; i < to; i++) {
        envelopes.addSlice(x, w, i);
      }
    }
    envelopes.settle(view.ratio, 1 / slicesPerPx);
    return envelopes;
  }

  /** The overview's audio, drawn again only for another waveform, another size or a part muted,
   * on the canvases of before when they have its size. */
  private overviewAudio(
    w: Waveform,
    stems: StemWave | null,
    heard: readonly number[],
    view: View,
  ): { full: OffscreenCanvas; played: OffscreenCanvas } {
    const cached = this.overview;
    const sized = cached && cached.width === view.width && cached.height === view.height;
    const same = sized && cached.w === w && cached.stems === stems;
    if (same && cached.heard === heard) return cached;
    const silhouettes = same ? cached.silhouettes : this.overviewSilhouettes(w, stems, view);
    const full = sized ? cached.full : new OffscreenCanvas(view.width, view.height);
    const played = sized ? cached.played : new OffscreenCanvas(view.width, view.height);
    const ctx = full.getContext('2d')!;
    ctx.clearRect(0, 0, view.width, view.height);
    const loudest = silhouettes.stackedLevel();
    if (loudest > 0) {
      const { height } = view;
      silhouettes.drawStack(ctx, this.palette, height, height - 1, 1 / loudest, heard);
    }
    const dimmed = played.getContext('2d')!;
    dimmed.clearRect(0, 0, view.width, view.height);
    dimmed.globalAlpha = PLAYED_OVERVIEW;
    dimmed.drawImage(full, 0, 0);
    const { width, height } = view;
    this.overview = { w, stems, heard, silhouettes, width, height, full, played };
    return this.overview;
  }

  /** The bands (the parts of a separated track) stacked on the bottom edge, each column the
   * blend of its slices' highest and their mean, the loudest to the whole height. */
  private overviewSilhouettes(w: Waveform, stems: StemWave | null, view: View): Silhouettes {
    const n = w.slices;
    const known = w.height.length;
    const envelopes = new Silhouettes(view.width, 0, stems, this.palette.style);
    for (let x = 0; x < view.width; x++) {
      const first = Math.floor((x / view.width) * n);
      const last = Math.min(Math.max(first + 1, Math.floor(((x + 1) / view.width) * n)), known);
      for (let i = first; i < last; i++) {
        envelopes.addSlice(x, w, i);
      }
    }
    // drawn as the library's overview is, whatever the width: its slices as wide as the ones of
    // that overview, so that the kicks do not show as teeth along a wide strip
    envelopes.settle(
      view.ratio,
      Math.max(view.width / n, view.width / (2 * OVERVIEW_POINTS)),
      OVERVIEW_PEAK,
    );
    return envelopes;
  }

  /** Another theme shown: its palette taken, what was drawn in the one before drawn again. */
  private followTheTheme() {
    const shown = palette();
    if (shown === this.palette) return;
    this.palette = shown;
    this.overlay = new OverlayPainter(shown);
    this.overview = null;
    this.tiles = null;
    this.lanes = null;
  }
}

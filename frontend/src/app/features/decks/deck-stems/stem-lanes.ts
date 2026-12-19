import { palette, type Palette } from '../../../shared/palette';
import { partsOfLanes, STEM_TOKENS } from '../../../shared/stem-parts';
import type { StemRows } from '../../../core/services/deck-stem-rows';

/** How faintly the lane of a part is drawn where it is separated but silent: the progress of
 * a separation shows along the lanes. */
const SEPARATED = 0.1;

/** How much of the played part is veiled. */
const PLAYED_VEIL = 0.6;

/**
 * Draws where each part of a separated track plays, a thin lane per part in its colour, one
 * over the other: the played part veiled, a line of the light at the position.
 */
export class StemLanesPainter {
  /** The lanes themselves, drawn again only for other levels, colours or another size. */
  private lanes: {
    activity: StemRows;
    palette: Palette;
    width: number;
    height: number;
    image: OffscreenCanvas;
  } | null = null;

  /** Draws the lanes of `activity` with the share `played` (0 to 1) of the track veiled. */
  draw(
    ctx: CanvasRenderingContext2D,
    activity: StemRows,
    played: number,
    size: { width: number; height: number; ratio: number },
  ) {
    const colours = palette();
    ctx.clearRect(0, 0, size.width, size.height);
    ctx.drawImage(this.image(activity, colours, size), 0, 0);
    const at = Math.round(played * size.width);
    ctx.globalAlpha = PLAYED_VEIL;
    ctx.fillStyle = colours.void;
    ctx.fillRect(0, 0, at, size.height);
    ctx.globalAlpha = 1;
    const line = Math.max(2, Math.round(2 * size.ratio));
    ctx.fillStyle = colours.light;
    ctx.fillRect(Math.min(Math.max(at - line / 2, 0), size.width - line), 0, line, size.height);
  }

  private image(
    activity: StemRows,
    colours: Palette,
    size: { width: number; height: number; ratio: number },
  ): OffscreenCanvas {
    const cached = this.lanes;
    if (
      cached &&
      cached.activity === activity &&
      cached.palette === colours &&
      cached.width === size.width &&
      cached.height === size.height
    ) {
      return cached.image;
    }
    const image = new OffscreenCanvas(size.width, size.height);
    const ctx = image.getContext('2d')!;
    const style = getComputedStyle(document.documentElement);
    const { parts: rows, covered } = activity;
    const parts = partsOfLanes(rows.length);
    const lane = size.height / rows.length;
    rows.forEach((levels, i) => {
      ctx.fillStyle = style.getPropertyValue(STEM_TOKENS[parts[i]]).trim();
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
        ctx.globalAlpha = Math.max(shown / 255, SEPARATED);
        ctx.fillRect(x, top, 1, height);
      }
    });
    this.lanes = { activity, palette: colours, width: size.width, height: size.height, image };
    return image;
  }
}

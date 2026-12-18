import { palette, type Palette } from '../../../shared/palette';
import type { StemPart } from '../../../core/models/backend';

/** The parts of a separated track, in the order of the lanes of its activity: the vocals and
 * the instrumental, or the four stems. */
export function partsOfLanes(count: number): readonly StemPart[] {
  return count === 4 ? ['vocals', 'drums', 'bass', 'melody'] : ['vocals', 'instrumental'];
}

/** The token of each part's colour: the instrumental is what the other instruments are. */
const TOKENS: Record<StemPart, string> = {
  vocals: '--pr-stem-vocals',
  drums: '--pr-stem-drums',
  bass: '--pr-stem-bass',
  melody: '--pr-stem-melody',
  instrumental: '--pr-stem-melody',
};

/** The colour of `part` as CSS reads it. */
export function stemColour(part: StemPart): string {
  return `var(${TOKENS[part]})`;
}

/** How much of the played part is veiled. */
const PLAYED_VEIL = 0.6;

/**
 * Draws where each part of a separated track plays, a thin lane per part in its colour, one
 * over the other: the played part veiled, a line of the light at the position.
 */
export class StemLanesPainter {
  /** The lanes themselves, drawn again only for other levels, colours or another size. */
  private lanes: {
    activity: Uint8Array[];
    palette: Palette;
    width: number;
    height: number;
    image: OffscreenCanvas;
  } | null = null;

  /** Draws the lanes of `activity` with the share `played` (0 to 1) of the track veiled. */
  draw(
    ctx: CanvasRenderingContext2D,
    activity: Uint8Array[],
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
    activity: Uint8Array[],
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
    const parts = partsOfLanes(activity.length);
    const lane = size.height / activity.length;
    activity.forEach((levels, i) => {
      ctx.fillStyle = style.getPropertyValue(TOKENS[parts[i]]).trim();
      const n = levels.length;
      const top = Math.round(i * lane);
      const height = Math.max(1, Math.round((i + 1) * lane) - top - size.ratio);
      for (let x = 0; x < size.width; x++) {
        const first = Math.floor((x / size.width) * n);
        const last = Math.max(first + 1, Math.floor(((x + 1) / size.width) * n));
        let shown = 0;
        for (let k = first; k < Math.min(last, n); k++) shown = Math.max(shown, levels[k]);
        if (shown === 0) continue;
        ctx.globalAlpha = shown / 255;
        ctx.fillRect(x, top, 1, height);
      }
    });
    this.lanes = { activity, palette: colours, width: size.width, height: size.height, image };
    return image;
  }
}

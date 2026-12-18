import { Injectable, Signal, signal } from '@angular/core';
import { invoke } from '@tauri-apps/api/core';

/** The points of a track's overview: its envelope height, red, green and blue each. */
export const OVERVIEW_POINTS = 240;
/** The tracks asked for at once, and how long the first one waits for company (ms). */
const BATCH = 48;
const BATCH_WAIT_MS = 40;

/**
 * The overview waveform of tracks of the library, as small as a list row shows it, before any
 * deck has played them. Asked for in batches, once each; a track whose waveform the library
 * does not know yet is asked for again the next time a row names it.
 */
@Injectable({ providedIn: 'root' })
export class OverviewService {
  private readonly known = new Map<string, ReturnType<typeof signal<Uint8Array | null>>>();
  private readonly waiting = new Set<string>();
  private timer: ReturnType<typeof setTimeout> | undefined;

  /** The overview of `path` (`OVERVIEW_POINTS` points of four bytes), `null` until it is known. */
  of(path: string): Signal<Uint8Array | null> {
    let overview = this.known.get(path);
    if (!overview) {
      overview = signal<Uint8Array | null>(null);
      this.known.set(path, overview);
      this.ask(path);
    }
    return overview;
  }

  /** Asks again for the tracks whose waveform was not known. */
  retry(path: string) {
    if (this.known.get(path)?.() === null && !this.waiting.has(path)) this.ask(path);
  }

  private ask(path: string) {
    this.waiting.add(path);
    this.timer ??= setTimeout(() => void this.flush(), BATCH_WAIT_MS);
  }

  private async flush() {
    this.timer = undefined;
    const paths = [...this.waiting].slice(0, BATCH);
    for (const path of paths) this.waiting.delete(path);
    if (this.waiting.size > 0) this.timer = setTimeout(() => void this.flush(), BATCH_WAIT_MS);
    if (paths.length === 0) return;
    const size = 1 + OVERVIEW_POINTS * 4;
    try {
      const bytes = new Uint8Array(
        await invoke<ArrayBuffer>('track_overviews', { paths, points: OVERVIEW_POINTS }),
      );
      paths.forEach((path, i) => {
        const item = bytes.subarray(i * size, (i + 1) * size);
        if (item[0] === 1) this.known.get(path)?.set(item.slice(1));
      });
    } catch {
      // the rows show no wave: the list is no less usable
    }
  }
}

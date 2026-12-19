import { effect, inject, signal, untracked } from '@angular/core';
import { invoke } from '@tauri-apps/api/core';
import { EngineService } from './engine.service';
import type { TrackInfo } from '../models/backend';

/** The separation is looked at again this often (ms) while it goes on. */
const POLL_MS = 1000;
/** The most seconds of the track whose rows are asked for at once. */
const CHUNK_S = 30;
/** The slices a second of the waveform's rows and of the lanes' (the backend's). */
const FINE_PER_S = 150;
const LANES_PER_S = 4;

/** What is known of each part of a separated track along it, as far as it is separated. */
export interface StemRows {
  /** A row per part, as long as the track's slices: zero where not read yet. */
  readonly parts: readonly Uint8Array[];
  /** A byte per slice, 1 where the rows are read; `null` where they all are. */
  readonly covered: Uint8Array | null;
  /** Changes with every slice more read, the arrays being filled in place. */
  readonly revision: number;
}

/** The stretches of a track that are separated: the number of parts, the slices of the
 * whole, and the ranges of slices. */
interface Cover {
  count: number;
  total: number;
  ranges: [number, number][];
}

function parseCover(buffer: ArrayBuffer): Cover | null {
  if (buffer.byteLength < 5) return null;
  const view = new DataView(buffer);
  const words = (buffer.byteLength - 1) / 4;
  const ranges: [number, number][] = [];
  for (let i = 1; i + 1 < words; i += 2) {
    ranges.push([view.getUint32(1 + 4 * i, true), view.getUint32(5 + 4 * i, true)]);
  }
  return { count: view.getUint8(0), total: view.getUint32(1, true), ranges };
}

/** What follows of one load's separation on a deck. */
interface Reading {
  key: string;
  loadId: number;
  /** Separated in parts so far: it goes on, or it stopped short. */
  partial: boolean;
  count: number;
  parts: Uint8Array[];
  read: Uint8Array;
  readSlices: number;
  revision: number;
  busy: boolean;
  /** Looked at again once the reading going on is through. */
  again: boolean;
  timer: ReturnType<typeof setTimeout> | null;
}

/**
 * What the backend tells of each part of a deck's separated track, a row of bytes per part
 * (`fine`: its waveform, else the lanes): read by stretches as they are separated, the track
 * being looked at every second while it goes on. Kept while the deck holds the track: a
 * waveform shown again (the phone back on its decks) has its rows at once.
 */
export abstract class DeckStemRows {
  private readonly engine = inject(EngineService);
  private readonly shown = signal<readonly (StemRows | null)[]>([]);
  private readonly readings: (Reading | null)[] = [];

  protected constructor(private readonly fine: boolean) {
    effect(() => {
      const tracks = this.engine.tracks();
      untracked(() => tracks.forEach((track, deck) => this.follow(deck, track)));
    });
  }

  of(deck: number): StemRows | null {
    return this.shown()[deck] ?? null;
  }

  /** Reads again whenever the load or its stems change, and once more when it is through. */
  private follow(deck: number, track: TrackInfo | null) {
    const key = track ? `${track.loadId} ${track.separation}` : '';
    const current = this.readings[deck] ?? null;
    if (current?.key === key) {
      const was = current.partial;
      current.partial = !!track?.partial;
      if (was && !current.partial) this.look(deck, current);
      return;
    }
    if (current?.timer) clearTimeout(current.timer);
    this.readings[deck] = null;
    this.publish(deck, null);
    if (!track) return;
    const reading: Reading = {
      key,
      loadId: track.loadId,
      partial: track.partial,
      count: 0,
      parts: [],
      read: new Uint8Array(0),
      readSlices: 0,
      revision: 0,
      busy: false,
      again: false,
      timer: null,
    };
    this.readings[deck] = reading;
    this.look(deck, reading);
  }

  /** Reads what is separated since last, then looks again in a moment if it goes on. */
  private async look(deck: number, reading: Reading) {
    if (reading.timer) clearTimeout(reading.timer);
    reading.timer = null;
    if (reading.busy) {
      reading.again = true;
      return;
    }
    reading.busy = true;
    try {
      do {
        reading.again = false;
        await this.readNew(deck, reading);
      } while (reading.again && this.readings[deck] === reading);
    } catch (e) {
      console.error('the stems of a separation not read', e);
    } finally {
      reading.busy = false;
    }
    if (this.readings[deck] === reading && reading.partial) {
      reading.timer = setTimeout(() => this.look(deck, reading), POLL_MS);
    }
  }

  private async readNew(deck: number, reading: Reading) {
    const cover = parseCover(
      await invoke<ArrayBuffer>('stem_cover', { deck, loadId: reading.loadId, fine: this.fine }),
    );
    if (!cover || this.readings[deck] !== reading) return;
    if (reading.parts.length !== cover.count || reading.read.length !== cover.total) {
      reading.count = cover.count;
      reading.parts = Array.from({ length: cover.count }, () => new Uint8Array(cover.total));
      reading.read = new Uint8Array(cover.total);
      reading.readSlices = 0;
    }
    const perChunk = CHUNK_S * (this.fine ? FINE_PER_S : LANES_PER_S);
    for (const [from, to] of this.unread(reading, cover)) {
      for (let start = from; start < to; start += perChunk) {
        const end = Math.min(start + perChunk, to);
        const bytes = new Uint8Array(
          await invoke<ArrayBuffer>('stem_rows', {
            deck,
            loadId: reading.loadId,
            fine: this.fine,
            from: start,
            to: end,
          }),
        );
        if (this.readings[deck] !== reading) return;
        const length = end - start;
        if (bytes.length !== length * reading.count) continue;
        reading.parts.forEach((part, i) =>
          part.set(bytes.subarray(i * length, (i + 1) * length), start),
        );
        reading.read.fill(1, start, end);
        reading.readSlices += length;
        reading.revision++;
        this.publish(deck, this.rowsOf(reading));
      }
    }
  }

  /** The stretches of `cover` not read yet. */
  private unread(reading: Reading, cover: Cover): [number, number][] {
    const stretches: [number, number][] = [];
    for (const [from, to] of cover.ranges) {
      let start = -1;
      for (let i = from; i <= to; i++) {
        const missing = i < to && reading.read[i] === 0;
        if (missing && start < 0) start = i;
        if (!missing && start >= 0) {
          stretches.push([start, i]);
          start = -1;
        }
      }
    }
    return stretches;
  }

  private rowsOf(reading: Reading): StemRows {
    const whole = reading.readSlices >= reading.read.length;
    return {
      parts: reading.parts,
      covered: whole ? null : reading.read,
      revision: reading.revision,
    };
  }

  private publish(deck: number, rows: StemRows | null) {
    this.shown.update((all) => {
      if ((all[deck] ?? null) === rows) return all;
      const next = [...all];
      next[deck] = rows;
      return next;
    });
  }
}

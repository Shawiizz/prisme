import { effect, inject, signal, untracked } from '@angular/core';
import { invoke } from '@tauri-apps/api/core';
import { EngineService } from './engine.service';
import type { TrackInfo } from '../models/backend';

/** The rows asked again this long (ms) after the asking failed. */
const RETRY_MS = 2000;

/**
 * What a backend command (`command`) tells of each part of a deck's separated track, a row of
 * bytes per part, once it is all separated. Kept while the deck holds the track: a waveform
 * shown again (the phone back on its decks) has its rows at once.
 */
export abstract class DeckStemRows {
  private readonly engine = inject(EngineService);
  private readonly parts = signal<readonly (Uint8Array[] | null)[]>([]);
  /** Per deck, the load and stems the rows were asked for. */
  private readonly askedFor: string[] = [];

  protected constructor(private readonly command: string) {
    effect(() => {
      const tracks = this.engine.tracks();
      untracked(() => tracks.forEach((track, deck) => this.ask(deck, track)));
    });
  }

  of(deck: number): Uint8Array[] | null {
    return this.parts()[deck] ?? null;
  }

  /** Asks again whenever the stems of the deck change: none until they are all there. */
  private ask(deck: number, track: TrackInfo | null) {
    const of = track ? `${track.loadId} ${track.separation} ${track.partial}` : '';
    if (of === (this.askedFor[deck] ?? '')) return;
    this.askedFor[deck] = of;
    this.show(deck, null);
    if (!track) return;
    invoke<ArrayBuffer>(this.command, { deck, loadId: track.loadId }).then(
      (buffer) => {
        const bytes = new Uint8Array(buffer);
        const count = bytes[0] ?? 0;
        if (this.askedFor[deck] !== of || !count) return;
        const slices = (bytes.length - 1) / count;
        this.show(
          deck,
          Array.from({ length: count }, (_, i) =>
            bytes.subarray(1 + i * slices, 1 + (i + 1) * slices),
          ),
        );
      },
      (e) => {
        console.error(`${this.command} not read`, e);
        // asked again a moment later, unless the track changed meanwhile
        setTimeout(() => {
          if (this.askedFor[deck] !== of) return;
          this.askedFor[deck] = '';
          this.ask(deck, this.engine.tracks()[deck]);
        }, RETRY_MS);
      },
    );
  }

  private show(deck: number, parts: Uint8Array[] | null) {
    this.parts.update((all) => {
      if ((all[deck] ?? null) === parts) return all;
      const next = [...all];
      next[deck] = parts;
      return next;
    });
  }
}

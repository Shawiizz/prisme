import { TestBed } from '@angular/core/testing';
import { signal } from '@angular/core';
import { EngineService } from './engine.service';
import { LayerService } from './layer.service';
import type { TrackInfo } from '../models/backend';

const track = (path: string) => ({ path }) as TrackInfo;

describe('LayerService', () => {
  const setUp = (decks: number) => {
    const deckIndexes = signal(Array.from({ length: decks }, (_, i) => i));
    const tracks = signal<(TrackInfo | null)[]>([null, null, null, null]);
    TestBed.configureTestingModule({
      providers: [{ provide: EngineService, useValue: { deckIndexes, tracks } }],
    });
    return { layers: TestBed.inject(LayerService), tracks };
  };

  it('shows both decks of two', () => {
    const { layers } = setUp(2);
    expect(layers.decks()).toEqual([0, 1]);
    expect(layers.count()).toBe(1);
  });

  it('shows the layer chosen of four', () => {
    const { layers } = setUp(4);
    expect(layers.count()).toBe(2);
    layers.choose(1);
    expect(layers.decks()).toEqual([2, 3]);
  });

  it('follows a track loaded on a deck of the other layer', () => {
    const { layers, tracks } = setUp(4);
    TestBed.tick();
    tracks.set([null, null, null, track('/music/a.mp3')]);
    TestBed.tick();
    expect(layers.decks()).toEqual([2, 3]);
    tracks.set([track('/music/b.mp3'), null, null, track('/music/a.mp3')]);
    TestBed.tick();
    expect(layers.decks()).toEqual([0, 1]);
  });

  it('does not leave a layer for a track that stays', () => {
    const { layers, tracks } = setUp(4);
    tracks.set([track('/music/a.mp3'), null, null, null]);
    TestBed.tick();
    layers.choose(1);
    tracks.set([track('/music/a.mp3'), null, null, null]);
    TestBed.tick();
    expect(layers.decks()).toEqual([2, 3]);
  });
});

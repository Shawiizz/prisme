import { TestBed } from '@angular/core/testing';
import { clearMocks } from '@tauri-apps/api/mocks';
import { mockBackend } from '../backend-mock';
import { OVERVIEW_POINTS, OverviewService } from './overview.service';

const ITEM = 1 + OVERVIEW_POINTS * 4;

/** The answer of the backend: a known waveform of `fill` for each of `known`, else unknown. */
function answer(known: Record<string, number>) {
  return (_command: string, args: Record<string, unknown>) => {
    const paths = args['paths'] as string[];
    const bytes = new Uint8Array(paths.length * ITEM);
    paths.forEach((path, i) => {
      if (path in known) bytes.fill(known[path], i * ITEM + 1, (i + 1) * ITEM);
      bytes[i * ITEM] = path in known ? 1 : 0;
    });
    return bytes.buffer;
  };
}

describe('OverviewService', () => {
  afterEach(() => clearMocks());

  it('asks once for the tracks wanted together, and tells each its own overview', async () => {
    const asked: string[][] = [];
    mockBackend((command, args) => {
      asked.push(args['paths'] as string[]);
      return answer({ '/a.mp3': 7 })(command, args);
    });
    const overviews = TestBed.inject(OverviewService);
    const a = overviews.of('/a.mp3');
    const b = overviews.of('/b.mp3');
    await vi.waitFor(() => expect(a()).not.toBeNull());
    expect(asked).toEqual([['/a.mp3', '/b.mp3']]);
    expect(a()?.length).toBe(OVERVIEW_POINTS * 4);
    expect(a()?.[0]).toBe(7);
    expect(b()).toBeNull();
  });

  it('asks again for a track whose waveform was not known, once a row names it again', async () => {
    const known: Record<string, number> = {};
    mockBackend((command, args) => answer(known)(command, args));
    const overviews = TestBed.inject(OverviewService);
    const a = overviews.of('/a.mp3');
    await vi.waitFor(() => expect(a()).toBeNull());
    await new Promise((resolve) => setTimeout(resolve, 80));
    known['/a.mp3'] = 3;
    overviews.retry('/a.mp3');
    await vi.waitFor(() => expect(a()?.[0]).toBe(3));
  });
});

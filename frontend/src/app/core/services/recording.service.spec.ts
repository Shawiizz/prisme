import { TestBed } from '@angular/core/testing';
import { ControlState } from '../models/engine';
import { EngineService } from './engine.service';
import { RecordingService } from './recording.service';
import type { RecordOption } from '../models/backend';

/** A pair of inputs of the engine, from `first`, as its card has it. */
function inputs(
  first: number,
  device: string | null,
  pair: number,
  deck: number | null,
): RecordOption {
  return { source: { kind: 'input', first }, inputs: { device, first: pair, deck } };
}

describe('RecordingService', () => {
  it('offers the master, then the inputs as their card numbers them, with the deck that reads them', () => {
    const recordOptions: RecordOption[] = [
      { source: { kind: 'master' }, inputs: null },
      inputs(2, 'UMC404HD', 2, 1),
      inputs(4, 'Mixer', 0, null),
    ];
    TestBed.inject(EngineService).controls.set({ routing: { recordOptions } } as ControlState);
    const offered = TestBed.inject(RecordingService).options();
    expect(offered.map((o) => [o.label, o.device])).toEqual([
      ['Master', null],
      ['Inputs 3-4: deck B', 'UMC404HD'],
      ['Inputs 1-2', 'Mixer'],
    ]);
    expect(offered.map((o) => o.source)).toEqual(recordOptions.map((o) => o.source));
  });

  it('records what is cabled to the recording, and leaves the choice with nothing cabled', () => {
    const engine = TestBed.inject(EngineService);
    const call = vi.spyOn(engine, 'call').mockImplementation(async () => true);
    const recording = TestBed.inject(RecordingService);
    const cabled = (recordCabled: boolean) =>
      engine.controls.set({
        routing: { recordCabled, recordOptions: [] },
      } as unknown as ControlState);
    cabled(false);
    expect(recording.startCabled()).toBe(false);
    expect(call).not.toHaveBeenCalled();
    cabled(true);
    expect(recording.startCabled()).toBe(true);
    expect(call).toHaveBeenCalledWith('start_recording', { source: { kind: 'cabled' } });
  });
});

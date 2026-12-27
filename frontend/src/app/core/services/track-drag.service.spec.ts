import { TestBed } from '@angular/core/testing';
import { TRACKS_DRAG_TYPE } from '../../shared/drag';
import { TrackDragService } from './track-drag.service';

describe('TrackDragService', () => {
  const drag = (type: string, types: string[] = [TRACKS_DRAG_TYPE]) => {
    const event = new Event(type, { bubbles: true });
    document.body.dispatchEvent(
      Object.assign(event, { dataTransfer: { types }, relatedTarget: null }),
    );
  };

  it('tells a track of the library dragged over the window, not files', () => {
    const { dragged } = TestBed.inject(TrackDragService);
    drag('dragover', ['Files']);
    expect(dragged()).toBe(false);
    drag('dragover');
    expect(dragged()).toBe(true);
  });

  it.each(['drop', 'dragend', 'dragleave', 'pointermove'])('is over at a %s', (end) => {
    const service = TestBed.inject(TrackDragService);
    drag('dragover');
    service.over.set(1);
    drag(end);
    expect([service.dragged(), service.over()]).toEqual([false, null]);
  });
});

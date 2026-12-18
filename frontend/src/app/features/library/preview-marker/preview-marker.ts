import { Component, ElementRef, computed, inject, input } from '@angular/core';
import { PreviewService, shareOf } from '../../../core/services/preview.service';

/**
 * Over the waveform of the row whose track is previewed: a line with a dot on top moving along
 * it, a baseline to travel on where the track has no waveform. A click seeks the preview.
 */
@Component({
  selector: 'app-preview-marker',
  template: `@if (at() !== null) {
    <span class="line" [style.left.%]="at()"></span>
  }`,
  styleUrl: './preview-marker.scss',
  host: {
    'aria-hidden': 'true',
    '[class.bare]': 'bare()',
    '(click)': 'seek($event)',
    '(dblclick)': '$event.stopPropagation()',
  },
})
export class PreviewMarker {
  /** The track has no waveform to show. */
  readonly bare = input(false);

  private readonly preview = inject(PreviewService);
  private readonly host = inject<ElementRef<HTMLElement>>(ElementRef);
  /** Where the line is, in percent of the cell, once the engine reports the preview. */
  protected readonly at = computed(() => {
    const share = this.preview.progress();
    return share === null ? null : share * 100;
  });

  protected seek(event: MouseEvent) {
    event.stopPropagation();
    const r = this.host.nativeElement.getBoundingClientRect();
    void this.preview.seek(shareOf(event.clientX - r.left, r.width));
  }
}

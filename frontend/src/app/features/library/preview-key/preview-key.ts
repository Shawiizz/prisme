import { Component, computed, inject, input } from '@angular/core';
import { TPipe } from '../../../core/i18n/t.pipe';
import { PreviewService } from '../../../core/services/preview.service';

/**
 * The key of a row that pre-listens its track in the headphones, from its first key point;
 * pressed again, it goes on to the next. A right click stops the preview.
 */
@Component({
  selector: 'app-preview-key',
  imports: [TPipe],
  template: `
    <button
      type="button"
      [class.is-on]="previewed()"
      [class.unheard]="!preview.heard()"
      [title]="label() | t"
      [attr.aria-label]="label() | t"
      [attr.aria-pressed]="previewed()"
      (click)="play($event)"
      (contextmenu)="stop($event)"
      (dblclick)="$event.stopPropagation()"
    >
      <svg viewBox="0 0 16 16" aria-hidden="true">
        <path d="M3 11V8a5 5 0 0 1 10 0v3" />
        <rect x="2" y="10" width="3" height="4" rx="1" />
        <rect x="11" y="10" width="3" height="4" rx="1" />
      </svg>
    </button>
  `,
  styleUrl: './preview-key.scss',
})
export class PreviewKey {
  readonly path = input.required<string>();
  /** Its track is previewed, or about to be. */
  readonly previewed = input(false);

  protected readonly preview = inject(PreviewService);
  protected readonly label = computed(() =>
    this.preview.heard()
      ? 'Preview in the headphones'
      : 'No headphones of their own to preview in: choose their outputs in the settings',
  );

  protected play(event: Event) {
    event.stopPropagation();
    void this.preview.play(this.path());
  }

  protected stop(event: Event) {
    event.preventDefault();
    event.stopPropagation();
    void this.preview.stop();
  }
}

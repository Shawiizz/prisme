import { Component, computed, inject } from '@angular/core';
import { Text, t } from '../../../core/i18n/i18n';
import { TPipe } from '../../../core/i18n/t.pipe';
import type { WaveBand, WaveColours, WaveStyle } from '../../../core/models/backend';
import { PreferencesService } from '../../../core/services/preferences.service';
import { palette, paletteVersion } from '../../../shared/palette';
import { channels } from '../../../shared/wave-spectrum';
import { WaveSample } from './wave-sample';

const STYLES: { id: WaveStyle; label: Text }[] = [
  { id: 'rekordbox', label: () => t('Rekordbox') },
  { id: 'prisme', label: () => t('Prisme') },
];

const BANDS: { id: WaveBand; label: Text }[] = [
  { id: 'low', label: () => t('Lows') },
  { id: 'mid', label: () => t('Mids') },
  { id: 'high', label: () => t('Highs') },
];

function hex(colour: string): string {
  return `#${channels(colour)
    .map((c) => c.toString(16).padStart(2, '0'))
    .join('')}`;
}

/** The style of the waveforms: each drawn on a made-up track, to be chosen by its look. */
@Component({
  selector: 'app-wave-style-picker',
  imports: [WaveSample, TPipe],
  template: `
    <div class="styles" role="radiogroup" [attr.aria-label]="'Waveform style' | t">
      @for (s of styles; track s.id) {
        <button
          class="style"
          role="radio"
          [attr.aria-checked]="chosen() === s.id"
          (click)="preferences.set('waveStyle', s.id)"
        >
          <app-wave-sample [style]="s.id" />
          <span>{{ s.label() }}</span>
        </button>
      }
    </div>
  `,
  styles: `
    .styles {
      display: flex;
      gap: 10px;
    }
    .style {
      display: flex;
      flex-direction: column;
      gap: 6px;
      width: 150px;
      padding: 8px;
      border: 1px solid var(--pr-line);
      border-radius: var(--pr-radius-sm, 4px);
      background: var(--pr-base);
      color: var(--pr-text-2);
      font: inherit;
      cursor: pointer;
      span {
        font-size: 12px;
      }
      &:hover {
        border-color: var(--pr-line-2);
      }
      &[aria-checked='true'] {
        border-color: var(--pr-light);
        color: var(--pr-text);
      }
      &:focus-visible {
        outline: 2px solid var(--pr-light);
        outline-offset: 2px;
      }
    }
    app-wave-sample {
      height: 34px;
    }
    :host-context(.phone) .style {
      flex: 1;
      width: auto;
    }
  `,
})
export class WaveStylePicker {
  protected readonly preferences = inject(PreferencesService);
  protected readonly styles = STYLES;
  protected readonly chosen = computed(() => this.preferences.ui().waveform.style);
}

/** The colours of the bands of the style shown: the theme's until the DJ picks his own. */
@Component({
  selector: 'app-wave-colours',
  imports: [TPipe],
  template: `
    <div class="colours">
      @for (b of bands; track b.id) {
        <label>
          <input
            type="color"
            [value]="shown()[b.id]"
            [attr.aria-label]="b.label()"
            (change)="pick(b.id, $any($event.target).value)"
          />
          <span>{{ b.label() }}</span>
        </label>
      }
      <button class="pr-btn pr-btn--sm" [disabled]="!picked()" (click)="reset()">
        {{ 'Reset' | t }}
      </button>
    </div>
  `,
  styles: `
    .colours {
      display: flex;
      align-items: center;
      gap: 14px;
    }
    label {
      display: flex;
      align-items: center;
      gap: 6px;
      font-size: 12px;
      color: var(--pr-text-2);
    }
    input[type='color'] {
      width: 30px;
      height: 24px;
      padding: 0;
      border: 1px solid var(--pr-line-2);
      border-radius: var(--pr-radius-sm, 4px);
      background: none;
      cursor: pointer;
    }
    :host-context(.phone) {
      .colours {
        justify-content: space-between;
        gap: 8px;
      }
      label {
        flex-direction: column;
      }
      input[type='color'] {
        width: 56px;
        height: 40px;
      }
    }
  `,
})
export class WaveColoursPicker {
  private readonly preferences = inject(PreferencesService);
  protected readonly bands = BANDS;
  private readonly look = computed(() => this.preferences.ui().waveform);
  private readonly mine = computed<WaveColours>(() => this.look()[this.look().style]);
  protected readonly picked = computed(() => {
    const mine = this.mine();
    return mine.low !== null || mine.mid !== null || mine.high !== null;
  });
  /** What each band is drawn in now: the DJ's, else the theme's. */
  protected readonly shown = computed<Record<WaveBand, string>>(() => {
    paletteVersion();
    const p = palette();
    const colours = this.look().style === 'prisme' ? p.spectrum : p;
    return { low: hex(colours.low), mid: hex(colours.mid), high: hex(colours.high) };
  });

  protected pick(band: WaveBand, colour: string) {
    void this.preferences.set('waveColour', { style: this.look().style, band, colour });
  }

  protected reset() {
    const mine = this.mine();
    for (const b of BANDS) {
      if (mine[b.id] !== null) {
        void this.preferences.set('waveColour', {
          style: this.look().style,
          band: b.id,
          colour: null,
        });
      }
    }
  }
}

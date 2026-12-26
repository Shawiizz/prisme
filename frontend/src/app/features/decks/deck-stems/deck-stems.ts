import {
  booleanAttribute,
  Component,
  computed,
  effect,
  ElementRef,
  inject,
  input,
  viewChild,
} from '@angular/core';
import { deckStems } from '../../../core/deck-stems';
import { t } from '../../../core/i18n/i18n';
import { TPipe } from '../../../core/i18n/t.pipe';
import { DeckKeysService } from '../../../core/services/deck-keys.service';
import { EngineService } from '../../../core/services/engine.service';
import { StemActivityService } from '../../../core/services/stem-activity.service';
import { AssignTarget, deckAction } from '../../../shared/assign/assign';
import { fitToDevicePixels, forgetCanvas } from '../../../shared/device-pixels';
import { Showing, everyFrame } from '../../../shared/frames';
import { palette } from '../../../shared/palette';
import { percent } from '../../../shared/readout';
import { stemColour } from '../../../shared/stem-parts';
import { StemLanesPainter } from './stem-lanes';
import type { StemPart } from '../../../core/models/backend';

/** What each part's key says. */
const LABELS: Record<StemPart, string> = {
  vocals: 'VOCAL',
  drums: 'DRUMS',
  bass: 'BASS',
  melody: 'MELO',
  instrumental: 'INST',
};

/**
 * The second band of a deck, what is in it: where each part of its separated track plays, and
 * a key per part to mute it, lit while it is heard. A track not separated has a key to separate it in place of the
 * lanes.
 */
@Component({
  selector: 'app-deck-stems',
  templateUrl: './deck-stems.html',
  styleUrl: './deck-stems.scss',
  host: { '[class.mirror]': 'mirror()', '[class.compact]': 'compact()' },
  imports: [AssignTarget, TPipe],
})
export class DeckStems {
  readonly deck = input.required<number>();
  /** The deck on the right of the mixer: its controls mirror the left one's, as on a booth. */
  readonly mirror = input(false, { transform: booleanAttribute });
  /** The keys alone, beside the whole track: no lanes. */
  readonly compact = input(false, { transform: booleanAttribute });

  private readonly engine = inject(EngineService);
  private readonly keys = inject(DeckKeysService);
  private readonly stemActivity = inject(StemActivityService);
  private readonly stems = deckStems(this.deck);
  private readonly canvas = viewChild<ElementRef<HTMLCanvasElement>>('lanes');
  private readonly painter = new StemLanesPainter();
  private readonly showing = new Showing();
  private readonly redraw = () => this.draw();
  protected readonly separation = this.stems.separation;
  protected readonly separating = this.stems.separating;
  protected readonly canSeparate = this.stems.canSeparate;
  private readonly resumable = this.stems.resumable;
  protected readonly separate = this.stems.separate;
  protected readonly percent = percent;
  protected readonly colour = stemColour;
  protected readonly labels = LABELS;
  protected readonly parts = computed(() =>
    this.stems.knobs().map((knob) => ({
      ...knob,
      title: t('{part}: click to mute or unmute', { part: knob.name }),
    })),
  );
  protected readonly activity = computed(() => this.stemActivity.of(this.deck()));
  /** The key to separate the track, in the place of the lanes: before its separation and once
   * it stopped short. While it goes, the lanes fill as it does. */
  protected readonly separable = computed(
    () => (this.separation() === 'none' && this.separating() === null) || this.resumable(),
  );
  protected readonly separateTitle = computed(() =>
    this.resumable()
      ? t('Separate this track again: its separation stopped short')
      : t('Separate this track into stems'),
  );
  protected readonly lanesTitle = computed(() =>
    this.activity()?.parts.length === 4
      ? t('Vocals, drums, bass and melody along the track')
      : t('Vocals and instrumental along the track'),
  );

  constructor() {
    everyFrame(this.redraw);
    // the canvas comes and goes with the stems
    effect((onCleanup) => {
      const canvas = this.canvas()?.nativeElement;
      if (canvas) onCleanup(() => forgetCanvas(canvas));
    });
  }

  protected action(name: string): string {
    return deckAction(this.deck(), name);
  }

  protected toggle(part: StemPart) {
    this.keys.toggleStem(this.deck(), part);
  }

  private draw() {
    const canvas = this.canvas()?.nativeElement;
    const activity = this.activity();
    const track = this.engine.tracks()[this.deck()];
    if (!canvas || !activity || !track) {
      // drawn again once shown, however still the deck
      this.showing.forget();
      return;
    }
    const { width, height } = fitToDevicePixels(canvas, this.redraw);
    const ctx = canvas.getContext('2d');
    if (!ctx || width === 0 || height === 0) return;
    const position = this.engine.livePosition(this.deck()) ?? 0;
    const share = track.durationS > 0 ? Math.min(Math.max(position / track.durationS, 0), 1) : 0;
    const shown = this.showing
      .start()
      .with(palette())
      .with(activity)
      .with(width)
      .with(height)
      .with(Math.round(share * width));
    if (shown.isNew()) {
      this.painter.draw(ctx, activity, share, {
        width,
        height,
        ratio: window.devicePixelRatio || 1,
      });
    }
  }
}

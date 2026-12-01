import { Component, DestroyRef, computed, inject, input, output } from '@angular/core';
import { PHONE } from '../../../core/platform';
import { EngineService } from '../../../core/services/engine.service';
import { PreferencesService } from '../../../core/services/preferences.service';
import { MixerService } from '../../../core/services/mixer.service';
import { PerformanceService } from '../../../core/services/performance.service';
import { Text, t } from '../../../core/i18n/i18n';
import { TPipe } from '../../../core/i18n/t.pipe';
import { Press } from '../../../shared/press';
import type { DeckActionId, Mark } from '../../../core/models/backend';
import { AssignTarget, deckAction } from '../../../shared/assign/assign';

/** A mark of the intro or the outro, as its key in the options shows it. */
interface MarkKey {
  mark: Mark;
  action: DeckActionId;
  key: Text;
  title: Text;
}

/** The intro and the outro, a row each, a key for where each starts and ends. */
const PARTS: readonly { label: Text; keys: readonly MarkKey[] }[] = [
  {
    label: () => t('Intro'),
    keys: [
      {
        mark: 'introStart',
        action: 'intro.start',
        key: () => t('START'),
        title: () =>
          t(
            'Start of the intro: the next track comes in from there · Click: set where the track is, then go there · Right click: delete',
          ),
      },
      {
        mark: 'introEnd',
        action: 'intro.end',
        key: () => t('END'),
        title: () =>
          t(
            'End of the intro · Click: set where the track is, then go there · Right click: delete',
          ),
      },
    ],
  },
  {
    label: () => t('Outro'),
    keys: [
      {
        mark: 'outroStart',
        action: 'outro.start',
        key: () => t('START'),
        title: () =>
          t(
            'Start of the outro: the Auto DJ mixes into the next track from there · Click: set where the track is, then go there · Right click: delete',
          ),
      },
      {
        mark: 'outroEnd',
        action: 'outro.end',
        key: () => t('END'),
        title: () =>
          t(
            'End of the outro: the mix ends there · Click: set where the track is, then go there · Right click: delete',
          ),
      },
    ],
  },
];

/**
 * What a deck does now and then rather than all the time, a row each: its motor (a brake, a
 * soft start, a spinback while held), jumps to the start and the end, the marks of the intro and
 * the outro, the track played backwards, the channel muted, the track repeated, the range of its
 * tempo fader, on the software mixer the channel fader starting and stopping it; and the track
 * taken off.
 */
@Component({
  selector: 'app-deck-options',
  template: `
    <div class="row">
      <span>{{ 'Motor' | t }}</span>
      <div class="keys">
        <button
          class="pr-btn pr-btn--sm"
          [class.pr-reach]="PHONE"
          [disabled]="!movable()"
          [title]="'Brake: the deck slows to a stop; stopped, it starts softly' | t"
          [appAssign]="action('brake')"
          (click)="performance.brake(deck())"
        >
          BRAKE
        </button>
        <button
          class="pr-btn pr-btn--sm"
          [class.pr-reach]="PHONE"
          [disabled]="!movable()"
          [title]="'Spinback: the record spun back while held, then it plays on' | t"
          [appAssign]="action('spinback')"
          (press)="spinBack(true)"
          (release)="spinBack(false)"
        >
          SPINBACK
        </button>
      </div>
    </div>
    <div class="row">
      <span>{{ 'Jump to' | t }}</span>
      <div class="keys">
        <button
          class="pr-btn pr-btn--sm"
          [class.pr-reach]="PHONE"
          [disabled]="!placeable()"
          [title]="'To the start of the track, playing or not as it was' | t"
          [appAssign]="action('start.keep')"
          (click)="engine.press(deck(), 'start.keep')"
        >
          {{ 'START' | t }}
        </button>
        <button
          class="pr-btn pr-btn--sm"
          [class.pr-reach]="PHONE"
          [disabled]="!placeable()"
          [title]="'To the very end of the track' | t"
          [appAssign]="action('end')"
          (click)="engine.press(deck(), 'end')"
        >
          {{ 'END' | t }}
        </button>
      </div>
    </div>
    @for (part of parts; track $index) {
      <div class="row">
        <span>{{ part.label() }}</span>
        <div class="keys">
          @for (key of part.keys; track key.mark) {
            <button
              class="pr-btn pr-btn--sm"
              [class.pr-reach]="PHONE"
              [class.is-on]="isSet(key.mark)"
              [disabled]="!loaded()"
              [title]="key.title()"
              [appAssign]="action(key.action)"
              (click)="pressMark(key, $event)"
              (contextmenu)="deleteMark(key, $event)"
            >
              {{ key.key() }}
            </button>
          }
        </div>
      </div>
    }
    <div class="row">
      <span>{{ 'Reverse' | t }}</span>
      <button
        class="pr-switch"
        role="switch"
        [attr.aria-checked]="reversed()"
        [attr.aria-label]="'Reverse' | t"
        [title]="'The track plays backwards; with slip, it comes back where it would be' | t"
        [appAssign]="action('reverse')"
        (click)="performance.setReverse(deck(), !reversed())"
      >
        <span></span>
      </button>
    </div>
    <div class="row">
      <span>{{ 'Mute the channel' | t }}</span>
      <button
        class="pr-switch"
        role="switch"
        [attr.aria-checked]="settings().mute"
        [attr.aria-label]="'Mute the channel' | t"
        [title]="'Silent in the master, still heard in the headphones' | t"
        [appAssign]="action('mute')"
        (click)="engine.setMute(deck(), !settings().mute)"
      >
        <span></span>
      </button>
    </div>
    <div class="row">
      <span>{{ 'Repeat the track' | t }}</span>
      <button
        class="pr-switch"
        role="switch"
        [attr.aria-checked]="settings().repeat"
        [attr.aria-label]="'Repeat the track' | t"
        [title]="'At the end, the track plays on from its start' | t"
        [appAssign]="action('repeat')"
        (click)="engine.setRepeat(deck(), !settings().repeat)"
      >
        <span></span>
      </button>
    </div>
    <div class="row">
      <span>{{ 'Tempo fader range' | t }}</span>
      <div class="pr-seg" role="radiogroup" [attr.aria-label]="'Tempo fader range' | t">
        @for (r of ranges(); track r) {
          <button
            role="radio"
            [class.pr-reach]="PHONE"
            [attr.aria-checked]="range() === r"
            (click)="engine.setTempoRange(deck(), r)"
          >
            ±{{ r * 100 }}
          </button>
        }
      </div>
    </div>
    @if (mixer.internal()) {
      <div class="row">
        <span>{{ 'Fader start' | t }}</span>
        <button
          class="pr-switch"
          role="switch"
          [attr.aria-checked]="settings().faderStart"
          [attr.aria-label]="'Fader start' | t"
          [title]="'The channel fader raised plays the deck; closed, it stops it on its cue' | t"
          [appAssign]="action('faderStart')"
          (click)="engine.setFaderStart(deck(), !settings().faderStart)"
        >
          <span></span>
        </button>
      </div>
    }
    <div class="row">
      <span>{{ 'Eject the track' | t }}</span>
      <button
        class="pr-btn pr-btn--sm"
        [class.pr-reach]="PHONE"
        [disabled]="!loaded()"
        [title]="'The deck left empty; playing, it asks first' | t"
        [appAssign]="action('eject')"
        (click)="eject()"
      >
        {{ 'EJECT' | t }}
      </button>
    </div>
  `,
  styles: `
    :host {
      display: grid;
    }
    .row {
      display: flex;
      align-items: center;
      justify-content: space-between;
      gap: var(--pr-space-3);
      min-height: 44px;
      font-size: var(--pr-size-small);
      color: var(--pr-text-2);
      & + & {
        border-top: 1px solid var(--pr-line);
      }
    }
    .row .pr-btn {
      padding: 0 7px;
      font: 600 10.5px / 1 var(--pr-font);
      letter-spacing: 0.04em;
    }
    .keys {
      display: flex;
      align-items: center;
      gap: var(--pr-space-1);
    }
    // a finger's room between the rows
    :host-context(.phone) .row {
      min-height: 60px;
    }
  `,
  imports: [Press, TPipe, AssignTarget],
})
export class DeckOptions {
  readonly deck = input.required<number>();
  /** The action `name` of this deck, for the assigning mode. */
  protected action(name: string): string {
    return deckAction(this.deck(), name);
  }
  /** The track was taken off the deck. */
  readonly ejected = output<void>();

  protected readonly engine = inject(EngineService);
  protected readonly performance = inject(PerformanceService);
  protected readonly mixer = inject(MixerService);
  private readonly preferences = inject(PreferencesService);
  protected readonly PHONE = PHONE;
  protected readonly ranges = computed(() => this.preferences.choices().tempoRanges);
  protected readonly range = computed(() => this.engine.decks()[this.deck()].tempoRange);
  protected readonly settings = computed(() => this.engine.decks()[this.deck()]);
  private readonly status = computed(() => this.engine.deckStatus(this.deck()));
  protected readonly reversed = computed(() => this.status()?.reverse ?? false);
  protected readonly loaded = computed(() => this.status()?.loaded ?? false);
  /** The motor moves a track that plays by itself: a record drives its own. */
  protected readonly movable = computed(() => this.status()?.canMotor ?? false);
  /** A jump moves a track a record in absolute mode does not hold. */
  protected readonly placeable = computed(() => this.status()?.canMove ?? false);

  protected readonly parts = PARTS;

  protected isSet(mark: Mark): boolean {
    return this.performance.mark(this.deck(), mark) !== null;
  }

  /** The mark's key pressed: set where the track is, else gone to; with Shift, deleted. */
  protected pressMark(key: MarkKey, event: MouseEvent) {
    if (event.shiftKey) {
      this.deleteMark(key, event);
      return;
    }
    this.engine.press(this.deck(), key.action);
  }

  protected deleteMark(key: MarkKey, event: MouseEvent) {
    event.preventDefault();
    this.engine.press(this.deck(), `${key.action}.delete` as DeckActionId);
  }

  /** The deck spun back: the one let go, even if the menu changed decks meanwhile. */
  private spun: number | null = null;

  constructor() {
    inject(DestroyRef).onDestroy(() => this.spinBack(false));
  }

  protected async eject() {
    if (await this.engine.press(this.deck(), 'eject')) this.ejected.emit();
  }

  protected spinBack(held: boolean) {
    if (held) {
      this.spun = this.deck();
      this.performance.spinBack(this.spun, true);
    } else if (this.spun !== null) {
      this.performance.spinBack(this.spun, false);
      this.spun = null;
    }
  }
}

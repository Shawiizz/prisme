import {
  Component,
  DestroyRef,
  ElementRef,
  computed,
  effect,
  inject,
  input,
  output,
  signal,
  viewChild,
} from '@angular/core';
import { PHONE } from '../../../core/platform';
import { EngineService } from '../../../core/services/engine.service';
import { FxChainsService } from '../../../core/services/fx-chains.service';
import { PreferencesService } from '../../../core/services/preferences.service';
import { MixerService } from '../../../core/services/mixer.service';
import { PerformanceService } from '../../../core/services/performance.service';
import { Text, t } from '../../../core/i18n/i18n';
import { TPipe } from '../../../core/i18n/t.pipe';
import { Press } from '../../../shared/press';
import type { DeckActionId, FxChainName, Mark } from '../../../core/models/backend';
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
      <span>{{ 'Effects' | t }}</span>
      <button
        class="pr-btn pr-btn--sm saved"
        [class.pr-reach]="PHONE"
        [attr.aria-expanded]="savedOpen()"
        (click)="savedOpen.set(!savedOpen())"
      >
        <span>{{ held()?.name ?? ('None' | t) }}</span>
        <svg viewBox="0 0 10 10" aria-hidden="true"><path d="M2 3.5 5 6.5 8 3.5" /></svg>
      </button>
    </div>
    @if (savedOpen()) {
      <div class="chains">
        @for (chain of chains.saved(); track chain.id) {
          <button
            class="chain"
            [class.is-held]="chain.id === held()?.id"
            [title]="'Click: put these effects on the deck · Right click: forget them' | t"
            (click)="chains.load(deck(), chain.id)"
            (contextmenu)="forget(chain, $event)"
          >
            {{ chain.name }}
          </button>
        }
        @if (naming()) {
          <input
            #nameInput
            class="pr-input"
            [placeholder]="'Name' | t"
            (keydown.enter)="save($any($event.target).value)"
            (keydown.escape)="naming.set(false); $event.stopPropagation()"
            (blur)="naming.set(false)"
          />
        } @else {
          <button class="chain add" (click)="naming.set(true)">
            {{ 'Save the current effects…' | t }}
          </button>
        }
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
    .saved {
      display: flex;
      align-items: center;
      gap: 5px;
      max-width: 140px;
      span {
        overflow: hidden;
        text-overflow: ellipsis;
        white-space: nowrap;
      }
      svg {
        flex: none;
        width: 9px;
        height: 9px;
        fill: none;
        stroke: currentColor;
        stroke-width: 1.4;
        stroke-linecap: round;
        stroke-linejoin: round;
      }
      &[aria-expanded='true'] svg {
        rotate: 180deg;
      }
    }
    .chains {
      display: grid;
      max-height: 132px;
      overflow-y: auto;
      margin-bottom: var(--pr-space-2);
      padding: 3px;
      border-radius: var(--pr-radius);
      background: var(--pr-raise);
    }
    .chain {
      display: flex;
      align-items: center;
      gap: 8px;
      height: 28px;
      padding: 0 8px;
      border: 0;
      border-radius: var(--pr-radius);
      background: none;
      font-size: var(--pr-size-small);
      text-align: left;
      color: var(--pr-text-2);
      &::before {
        content: '';
        flex: none;
        width: 5px;
        height: 5px;
        border-radius: 50%;
      }
      &:hover {
        background: var(--pr-raise-2);
        color: var(--pr-text);
      }
      &.is-held {
        color: var(--pr-text);
        &::before {
          background: var(--pr-light);
        }
      }
      &.add {
        color: var(--pr-text-3);
        &::before {
          display: none;
        }
      }
    }
    .chains .pr-input {
      height: 28px;
      margin: 0;
      font-size: var(--pr-size-small);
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
  protected readonly chains = inject(FxChainsService);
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

  protected readonly held = computed(() => this.chains.held(this.deck()));
  /** The saved chains are listed, and the name of a chain to keep is being typed. */
  protected readonly savedOpen = signal(false);
  protected readonly naming = signal(false);
  private readonly nameInput = viewChild<ElementRef<HTMLInputElement>>('nameInput');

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
    effect(() => this.nameInput()?.nativeElement.focus());
  }

  protected async save(name: string) {
    const trimmed = name.trim();
    if (trimmed && (await this.chains.save(this.deck(), trimmed))) this.naming.set(false);
  }

  protected forget(chain: FxChainName, event: MouseEvent) {
    event.preventDefault();
    this.chains.forget(chain.id);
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

import { booleanAttribute, Component, computed, DestroyRef, inject, input } from '@angular/core';
import { PADS } from '../../../core/models/engine';
import { EFFECT_NAMES } from '../../../core/effects';
import { Text, labelText, t } from '../../../core/i18n/i18n';
import { TPipe } from '../../../core/i18n/t.pipe';
import { DeckPadsStateService, PadMode } from '../../../core/services/deck-pads-state.service';
import { EngineService } from '../../../core/services/engine.service';
import { PadKeysService } from '../../../core/services/pad-keys.service';
import { AssignTarget, deckAction } from '../../../shared/assign/assign';
import { formatBeats } from '../../../shared/beats';
import { hexColor } from '../../../shared/track-colors';
import type { EffectKind, PadPage, PageLights } from '../../../core/models/backend';

/** A row of the list: what a pad is, what it holds, and whether it is on. */
interface PadRow {
  name: string;
  value: string;
  /** The colour of its square, if not its mode's: a hot cue's. */
  color: string | null;
  /** Something is on it: an empty pad (no cue, no sound) is dashed. */
  set: boolean;
  lit: boolean;
  /** A loop or a jump of the deck's size, an effect sounding in another slot. */
  marked: boolean;
  title: string;
  /** The action it performs, for the assigning mode. */
  assign: string | null;
}

const MODES: readonly { id: PadMode; key: string; name: Text }[] = [
  { id: 'cues', key: 'CUE', name: () => t('Hot cues') },
  { id: 'loops', key: 'LOOP', name: () => t('Loops') },
  { id: 'roll', key: 'ROLL', name: () => t('Rolls') },
  { id: 'jump', key: 'JUMP', name: () => t('Beat jumps') },
  { id: 'slice', key: 'SLICE', name: () => t('Slicer') },
  { id: 'cut', key: 'CUT', name: () => t('Fader cuts') },
  { id: 'fx', key: 'FX', name: () => t('Effects') },
  { id: 'sampler', key: 'SMPL', name: () => t('Sampler') },
];

/** What the pads of a mode are called, before their value. */
const WORDS: Partial<Record<PadMode, string>> = {
  loops: 'LOOP',
  roll: 'ROLL',
  jump: 'JUMP',
  slice: 'SLICE',
  cut: 'CUT',
};

/** An effect's name on a pad. */
const EFFECT_PADS: Record<EffectKind, string> = {
  echo: 'ECHO',
  pingPong: 'PING',
  reverb: 'VERB',
  flanger: 'FLANGE',
  phaser: 'PHASE',
  filter: 'FILTER',
  gate: 'GATE',
  bitcrusher: 'CRUSH',
};

/** Hot cues and sounds come on two pages. */
const PAGED_PADS = PADS * 2;
const NO_LIGHTS: PageLights = { lit: 0, marked: 0 };

const isPage = (mode: PadMode): mode is PadPage => mode !== 'cues' && mode !== 'sampler';
/** Pad `pad` of a page is lit, or marked. */
const bit = (bits: number, pad: number) => (bits & (1 << pad)) !== 0;
/** 83.4 -> "1:23". */
const clock = (seconds: number) =>
  `${Math.floor(seconds / 60)}:${String(Math.floor(seconds % 60)).padStart(2, '0')}`;

/**
 * The left of a deck's third band: a rail of keys for the mode of its pads (hot cues, loops,
 * rolls, beat jumps, the slicer, fader cuts, effects, the sampler), the list of eight pads as a
 * named line with its value each, and under it the mode's name with the page of its pads.
 * Hot cues and sounds come on two pages. The mode follows the pad mode keys of a controller
 * (`deck1.pads.fx`); the page is the screen's own.
 */
@Component({
  selector: 'app-deck-pads',
  templateUrl: './deck-pads.html',
  styleUrl: './deck-pads.scss',
  host: { '[attr.data-mode]': 'mode()', '[class.mirror]': 'mirror()' },
  imports: [AssignTarget, TPipe],
})
export class DeckPads {
  readonly deck = input.required<number>();
  /** The deck on the right of the mixer: its controls mirror the left one's, as on a booth. */
  readonly mirror = input(false, { transform: booleanAttribute });

  private readonly engine = inject(EngineService);
  private readonly keys = inject(PadKeysService);
  private readonly state = inject(DeckPadsStateService);
  protected readonly modes = MODES;
  protected readonly mode = computed(() => this.state.mode(this.deck()));
  protected readonly modeName = computed(() => MODES.find((m) => m.id === this.mode())!.name());

  private readonly status = computed(() => this.engine.deckStatus(this.deck()));
  private readonly loaded = computed(() => this.status()?.loaded ?? false);
  private readonly canMove = computed(() => this.status()?.canMove ?? false);
  private readonly samplesPlaying = computed(() => this.status()?.samplesPlaying ?? 0);
  private readonly lights = computed(
    () => {
      const mode = this.mode();
      return (isPage(mode) && this.status()?.lights.pads[mode]) || NO_LIGHTS;
    },
    { equal: (a, b) => a.lit === b.lit && a.marked === b.marked },
  );
  private readonly samples = computed(() => this.engine.decks()[this.deck()]?.samples ?? []);
  /** The pads of the mode as the backend sets them out, if it is one of its modes. */
  private readonly named = computed(() => {
    const mode = this.mode();
    return this.keys.pages().find((p) => p.page === mode)?.pads ?? [];
  });
  /** Effects and sounds work on any deck; hot cues and fader cuts on a track, even one its
   * record holds in place (a hot cue set is not jumped to then); the rest needs a track that
   * can move. */
  protected readonly enabled = computed(() => {
    switch (this.mode()) {
      case 'fx':
      case 'sampler':
        return true;
      case 'cues':
      case 'cut':
        return this.loaded();
      default:
        return this.canMove();
    }
  });

  private readonly pads = computed<PadRow[]>(() => {
    switch (this.mode()) {
      case 'cues':
        return Array.from({ length: PAGED_PADS }, (_, slot) => this.cuePad(slot));
      case 'sampler':
        return Array.from({ length: PAGED_PADS }, (_, slot) => this.samplePad(slot));
      default:
        return this.actionPads();
    }
  });
  protected readonly pageKeys = computed(() =>
    Array.from({ length: Math.ceil(this.pads().length / PADS) }, (_, page) => page),
  );
  protected readonly page = computed(() =>
    Math.min(this.state.page(this.deck()), this.pageKeys().length - 1),
  );
  protected readonly shown = computed(() => {
    const first = this.page() * PADS;
    return this.pads().slice(first, first + PADS);
  });

  /** What lets go each pad held, by the pointer holding it: the action and deck it pressed,
   * even if the mode or the deck changed since. */
  private readonly held = new Map<number, () => void>();

  constructor() {
    void this.keys.loadPages();
    inject(DestroyRef).onDestroy(() => {
      for (const release of this.held.values()) release();
      this.held.clear();
    });
  }

  protected choose(mode: PadMode) {
    this.state.choose(this.deck(), mode);
  }

  protected turn(page: number) {
    this.state.turn(this.deck(), page);
  }

  protected press(index: number, event: PointerEvent) {
    // the right button is the pad's menu, not a press
    if (event.button !== 0) return;
    (event.currentTarget as Element).setPointerCapture(event.pointerId);
    const release = this.start(this.page() * PADS + index, event.shiftKey);
    if (release) this.held.set(event.pointerId, release);
  }

  protected release(event: PointerEvent) {
    const release = this.held.get(event.pointerId);
    this.held.delete(event.pointerId);
    release?.();
  }

  /** A press from the keyboard, which no pointer made: held and let go at once. */
  protected key(index: number, event: MouseEvent) {
    if (event.detail === 0) this.start(this.page() * PADS + index, false)?.();
  }

  /** Right click deletes a hot cue, stops a sound playing, or else takes it off its pad. */
  protected remove(index: number, event: MouseEvent) {
    event.preventDefault();
    const deck = this.deck();
    const slot = this.page() * PADS + index;
    if (this.mode() === 'cues') this.keys.deleteHotCue(deck, slot);
    if (this.mode() === 'sampler') this.keys.takeSampleOff(deck, slot);
  }

  /** Presses pad `pad`; what lets it go, for a pad held. */
  private start(pad: number, shift: boolean): (() => void) | null {
    const deck = this.deck();
    switch (this.mode()) {
      case 'cues':
        if (shift) this.keys.deleteHotCue(deck, pad);
        else this.keys.pressHotCue(deck, pad);
        return null;
      case 'sampler':
        if (!this.samples()[pad]) this.keys.chooseSample(deck, pad);
        else if (shift) this.keys.clearSample(deck, pad);
        else this.keys.triggerSample(deck, pad);
        return null;
      case 'fx': {
        const effect = this.named()[pad]?.effect;
        if (!effect) return null;
        const slot = this.keys.shownSlot(deck);
        this.keys.pressEffect(deck, slot, effect, true);
        return () => this.keys.pressEffect(deck, slot, effect, false);
      }
      default: {
        const action = this.named()[pad]?.action;
        if (action === undefined) return null;
        this.keys.pad(deck, action, true);
        return () => this.keys.pad(deck, action, false);
      }
    }
  }

  private actionPads(): PadRow[] {
    const mode = this.mode();
    const { lit, marked } = this.lights();
    // the size marked means nothing over pads that cannot be pressed
    const marks = this.enabled() ? marked : 0;
    return this.named().map((pad, i) => {
      const row = { color: null, set: true, lit: bit(lit, i), marked: bit(marks, i) };
      return pad.effect
        ? { ...row, ...this.effectPad(pad.effect), assign: this.effectAction(pad.effect) }
        : {
            ...row,
            name: WORDS[mode] ?? '',
            value: pad.caption,
            title: labelText(pad.label),
            assign: deckAction(this.deck(), pad.action),
          };
    });
  }

  private effectPad(effect: EffectKind): Pick<PadRow, 'name' | 'value' | 'title'> {
    const slot = this.engine.decks()[this.deck()]?.fx.slots[this.keys.shownSlot(this.deck())];
    return {
      name: EFFECT_PADS[effect],
      value: slot?.kind === effect ? formatBeats(slot.beats) : '',
      title: EFFECT_NAMES[effect](),
    };
  }

  private effectAction(effect: EffectKind): string {
    const slot = this.keys.shownSlot(this.deck());
    return deckAction(this.deck(), `${slot === 0 ? 'fx' : `fx${slot + 1}`}.${effect}`);
  }

  private cuePad(slot: number): PadRow {
    const assign = deckAction(this.deck(), `hotcue${slot + 1}`);
    const cue = this.keys.hotCue(this.deck(), slot);
    if (!cue) {
      return {
        name: `${slot + 1}`,
        value: '',
        color: null,
        set: false,
        lit: false,
        marked: false,
        title: t('Click: set · Shift-click or right click: delete'),
        assign,
      };
    }
    const loop = cue.loopLengthS !== null;
    return {
      name: cue.label || `${slot + 1}${loop ? ' ↻' : ''}`,
      value: clock(cue.positionS),
      color: hexColor(cue.color),
      set: true,
      lit: false,
      marked: false,
      title: loop
        ? t('Saved loop {n} · Shift-click or right click: delete', { n: slot + 1 })
        : t('Hot cue {n} · Shift-click or right click: delete', { n: slot + 1 }),
      assign,
    };
  }

  private samplePad(slot: number): PadRow {
    const assign = deckAction(this.deck(), `sample${slot + 1}`);
    const sound = this.samples()[slot] ?? null;
    if (!sound) {
      return {
        name: `${slot + 1}`,
        value: '',
        color: null,
        set: false,
        lit: false,
        marked: false,
        title: t('Click: choose a sound'),
        assign,
      };
    }
    return {
      name: sound,
      value: '',
      color: null,
      set: true,
      lit: (this.samplesPlaying() & (1 << slot)) !== 0,
      marked: false,
      title: t('{name} · Click: play · Right click: stop, then remove · Shift-click: remove', {
        name: sound,
      }),
      assign,
    };
  }
}

import { Component, computed, inject, signal } from '@angular/core';
import { EngineService } from '../../../core/services/engine.service';
import { FxService, UnitOn } from '../../../core/services/fx.service';
import { EFFECT_NAMES, EFFECT_PADS, PARAM2 } from '../../../core/effects';
import { t } from '../../../core/i18n/i18n';
import { TPipe } from '../../../core/i18n/t.pipe';
import { Knob } from '../../../shared/knob/knob';
import { formatBeats } from '../../../shared/beats';
import { percent } from '../../../shared/readout';
import { deckLetter } from '../../../shared/time';
import { AssignTarget } from '../../../shared/assign/assign';
import { FxSaved } from '../fx-saved/fx-saved';
import type { EffectKind } from '../../../core/models/backend';

const EFFECTS = Object.keys(EFFECT_PADS) as EffectKind[];

/**
 * The unit of effects of the software mixer, played on the master or on the decks chosen
 * together, after their own effects and faders: where it plays, its eight effects on the pads,
 * the slot of its chain they and the knobs act on, and the whole chain on or off.
 */
@Component({
  selector: 'app-fx-unit',
  templateUrl: './fx-unit.html',
  styleUrl: './fx-unit.scss',
  imports: [Knob, TPipe, AssignTarget, FxSaved],
})
export class FxUnit {
  protected readonly fx = inject(FxService);
  private readonly engine = inject(EngineService);
  protected readonly unit = this.fx.unit;
  protected readonly percent = percent;
  /** The slot the pads and knobs act on. */
  protected readonly slot = signal(0);
  protected readonly effect = computed(() => this.unit().slots[this.slot()]);
  /** The actions' name of the chosen slot: `unit.fx`, `unit.fx2`, `unit.fx3`. */
  protected readonly slotId = computed(() =>
    this.slot() === 0 ? 'unit.fx' : `unit.fx${this.slot() + 1}`,
  );
  /** Where it can play: the master, each deck in use. */
  protected readonly places = computed(() => {
    const unit = this.unit();
    const decks = this.engine.deckIndexes().map((deck) => ({
      on: deck as UnitOn,
      label: deckLetter(deck),
      played: unit.decks[deck],
      id: `unit.deck${deck + 1}`,
      title: t('The effects on deck {deck}, after its fader', { deck: deckLetter(deck) }),
    }));
    const master = {
      on: 'master' as UnitOn,
      label: 'MASTER',
      played: unit.master,
      id: 'unit.master',
      title: t('The effects on the whole master'),
    };
    return [master, ...decks];
  });
  /** Playing on nothing: no deck chosen, nor the master. */
  protected readonly nowhere = computed(() => !this.places().some((p) => p.played));
  /** A key per slot of the chain: chosen in the light, marked while its effect is on. */
  protected readonly slotKeys = computed(() =>
    this.unit().slots.map((fx, slot) => ({
      on: fx.enabled,
      title: fx.enabled
        ? t('Effect {n}: {effect}', { n: slot + 1, effect: EFFECT_NAMES[fx.kind]() })
        : t('Effect {n}: off', { n: slot + 1 }),
    })),
  );
  /** The eight effects: the chosen slot's lit while it plays, marked while another slot does. */
  protected readonly pads = computed(() => {
    const slots = this.unit().slots;
    return EFFECTS.map((kind) => ({
      kind,
      ...EFFECT_PADS[kind],
      title: EFFECT_PADS[kind].title(),
      active: slots[this.slot()].enabled && slots[this.slot()].kind === kind,
      elsewhere: slots.some((fx, slot) => slot !== this.slot() && fx.enabled && fx.kind === kind),
    }));
  });
  protected readonly chainTitle = computed(() =>
    this.unit().enabled
      ? t('Effects on, each as its key says. Click to bypass them all')
      : t('Effects bypassed: none sounds. Click to hear them again'),
  );
  /** The second knob of the chosen slot's effect. */
  protected readonly param2 = computed(() => {
    const knob = PARAM2[this.effect().kind];
    return { label: knob.label, name: knob.name() };
  });

  /** A length in beats, with its unit: under keys that halve and double it. */
  protected beats(beats: number): string {
    const count = formatBeats(beats);
    return Math.abs(beats) > 1
      ? t('{beats} beats', { beats: count })
      : t('{beats} beat', { beats: count });
  }
}

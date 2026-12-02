import { Injectable, computed, inject } from '@angular/core';
import { EngineService } from './engine.service';
import { sameItems } from '../same';
import type { ActionId, EffectKind, FxUnit, SavedFxChain } from '../models/backend';

/** What a slot's action is named after its slot's id. */
type FxName = '' | `.${EffectKind}` | '.mix' | '.amount' | '.param2' | '.beats';

/** A chain of beat effects: a deck's, by its place, or the unit's played on the mix. */
export type FxChainId = number | 'unit';

/** What the unit of effects is played on: the master, or a deck by its place. */
export type UnitOn = 'master' | number;

/** The id of an action of a slot of a chain: `deck1.fx…` or `unit.fx…` for the first,
 * `…fx2…` and `…fx3…` for the next. */
const fxId = (chain: FxChainId, slot: number, name: FxName = ''): ActionId => {
  const at = slot === 0 ? (`fx${name}` as const) : (`fx${slot + 1}${name}` as const);
  return chain === 'unit' ? `unit.${at}` : `deck${chain + 1}.${at}`;
};

/**
 * The chains of beat effects, each deck's and the unit's of the software mixer: in each slot,
 * which effect, on or off, its level, its two knobs and its period; the whole chain on or off.
 * Each slot of a deck's chain on the part of the track chosen, the slot the pads and knobs of
 * the screen act on, and the slot a controller's knobs are focused on, if any; what the unit is played on.
 */
@Injectable({ providedIn: 'root' })
export class FxService {
  private readonly engine = inject(EngineService);
  /** The slot each deck's effect knobs are focused on, as the backend keeps it. */
  private readonly focusedSlots = computed<(number | null)[]>(
    () => this.engine.told().perform.map((d) => d.fxFocus),
    { equal: sameItems },
  );
  /** The slot each deck's pads and knobs act on, as the backend keeps it. */
  private readonly shownSlots = computed<number[]>(
    () => this.engine.told().perform.map((d) => d.fxShown),
    { equal: sameItems },
  );

  /** The unit of effects, as the backend keeps it. */
  readonly unit = computed<FxUnit>(() => this.engine.told().mixer.unit);
  /** An effect of the unit plays on something. */
  readonly unitPlaying = computed(() => {
    const unit = this.unit();
    const somewhere = unit.master || unit.decks.some(Boolean);
    return unit.enabled && somewhere && unit.slots.some((slot) => slot.enabled);
  });

  /** The chains of effects saved, in the order saved. */
  readonly savedChains = computed<SavedFxChain[]>(() => this.engine.told().mixer.fxChains);

  /** The id of the chain saved put on `chain` last, if any. */
  saved(chain: FxChainId): number | null {
    return chain === 'unit' ? this.unit().saved : this.engine.decks()[chain].fx.saved;
  }

  /** The effects of `chain` kept as `name`, over the chain saved of that name if one is. */
  saveChain(chain: FxChainId, name: string) {
    return this.engine.call('save_fx_chain', { deck: chain === 'unit' ? null : chain, name });
  }

  /** The chain saved `id` put on `chain`: each slot's effect, on or off, knobs and period. */
  loadChain(chain: FxChainId, id: number) {
    return this.engine.call('load_fx_chain', { deck: chain === 'unit' ? null : chain, id });
  }

  deleteChain(id: number) {
    return this.engine.call('delete_fx_chain', { id });
  }

  /** The slot the pads and knobs of the screen act on. */
  chosen(deck: number): number {
    return this.shownSlots()[deck];
  }

  choose(deck: number, slot: number) {
    return this.engine.call('show_fx_slot', { deck, slot });
  }

  /** The slot a controller's knobs act on as Mixxx's focused effect, if one is. */
  focused(deck: number): number | null {
    return this.focusedSlots()[deck];
  }

  /** Puts `kind` in the slot and switches it on; pressed again, switches it off. */
  press(chain: FxChainId, slot: number, kind: EffectKind) {
    return this.engine.perform(fxId(chain, slot, `.${kind}`), 1);
  }

  setMix(chain: FxChainId, slot: number, mix: number) {
    return this.engine.perform(fxId(chain, slot, '.mix'), mix);
  }

  setAmount(chain: FxChainId, slot: number, amount: number) {
    return this.engine.perform(fxId(chain, slot, '.amount'), amount);
  }

  setParam2(chain: FxChainId, slot: number, param2: number) {
    return this.engine.perform(fxId(chain, slot, '.param2'), param2);
  }

  /** The slot's period halved (-1) or doubled (1) so many times, from 1/8 beat to 8. */
  stepBeats(chain: FxChainId, slot: number, steps: number) {
    return this.engine.perform(fxId(chain, slot, '.beats'), steps);
  }

  /** The whole chain on or off, each slot keeping its own switch. */
  setChainEnabled(chain: FxChainId, enabled: boolean) {
    return this.engine.turn(
      chain === 'unit' ? 'unit.fx.chain' : `deck${chain + 1}.fx.chain`,
      enabled,
    );
  }

  /** The unit played on the master instead of any deck, or on a deck instead of the master;
   * or no more. */
  setUnitOn(on: UnitOn, played: boolean) {
    return this.engine.turn(on === 'master' ? 'unit.master' : `unit.deck${on + 1}`, played);
  }

  /** The slot the screen shows on the next part of the track it can be on, after the last on
   * the whole deck again. */
  nextPart(deck: number) {
    return this.engine.press(deck, 'fx.part');
  }
}

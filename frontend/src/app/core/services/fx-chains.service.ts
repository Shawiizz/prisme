import { Injectable, computed, inject } from '@angular/core';
import { EngineService } from './engine.service';
import type { FxChainName } from '../models/backend';

/** The chains of effects saved under a name, and the one each deck last had put on it. */
@Injectable({ providedIn: 'root' })
export class FxChainsService {
  private readonly engine = inject(EngineService);

  readonly saved = computed<readonly FxChainName[]>(() => this.engine.told().mixer.fxChains);

  /** The saved chain `deck` last had put on it, unless it was forgotten since. */
  held(deck: number): FxChainName | null {
    const id = this.engine.decks()[deck]?.fx.saved;
    return this.saved().find((chain) => chain.id === id) ?? null;
  }

  load(deck: number, id: number) {
    return this.engine.call('load_fx_chain', { deck, id });
  }

  /** The effects of `deck` kept as `name`, over the chain of that name if there is one. */
  save(deck: number, name: string) {
    return this.engine.call('save_fx_chain', { deck, name });
  }

  forget(id: number) {
    return this.engine.call('delete_fx_chain', { id });
  }
}

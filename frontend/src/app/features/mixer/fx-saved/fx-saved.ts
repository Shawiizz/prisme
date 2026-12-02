import { Component, ElementRef, computed, inject, input, signal, viewChild } from '@angular/core';
import { FxChainId, FxService } from '../../../core/services/fx.service';
import { TPipe } from '../../../core/i18n/t.pipe';
import { Dismiss, overlay } from '../../../shared/overlay';
import { Sheet } from '../../../shared/sheet';
import { PHONE } from '../../../core/platform';

/**
 * The key of the chains of effects saved, named after the one the chain holds, and under it
 * while asked for the chains: one put back on the chain by a click, forgotten by its cross;
 * the chain as it is kept under a name.
 */
@Component({
  selector: 'app-fx-saved',
  template: `
    <button
      class="pr-btn pr-btn--sm key"
      [class.is-on]="open()"
      [class.pr-over-veil]="open()"
      [attr.aria-expanded]="open()"
      [title]="'Saved chains of effects: put one back, or keep this one' | t"
      (click)="toggle()"
    >
      {{ held()?.name ?? ('Chains' | t) }}
    </button>
    @if (open()) {
      <div class="pr-veil" [class.pr-veil--dim]="PHONE" (dismiss)="sheet().close()"></div>
      <div
        class="panel"
        [class.pr-popover]="!PHONE"
        [class.pr-sheet]="PHONE"
        [class.upward]="upward()"
        prSheet
        (dismissed)="open.set(false)"
      >
        <span class="pr-label">{{ 'Saved chains' | t }}</span>
        @for (saved of fx.savedChains(); track saved.id) {
          <div class="row">
            <button
              class="pr-btn pr-btn--sm name"
              [class.is-on]="saved.id === held()?.id"
              [title]="'Put this chain back' | t"
              (click)="load(saved.id)"
            >
              {{ saved.name }}
            </button>
            <button
              class="pr-btn pr-btn--sm"
              [title]="'Forget this chain' | t"
              [attr.aria-label]="'Forget this chain' | t"
              (click)="fx.deleteChain(saved.id)"
            >
              ×
            </button>
          </div>
        } @empty {
          <p class="hint">{{ 'None yet: name this chain to keep it' | t }}</p>
        }
        <div class="row">
          <input
            #name
            class="pr-input name"
            [value]="held()?.name ?? ''"
            [placeholder]="'Name' | t"
            [attr.aria-label]="'Name of the chain saved' | t"
            (keydown.enter)="save(name.value)"
          />
          <button class="pr-btn pr-btn--sm" (click)="save(name.value)">{{ 'Save' | t }}</button>
        </div>
      </div>
    }
  `,
  styles: `
    // the key fills the host: where it stands sets its size and its type
    :host {
      position: relative;
      flex: none;
      display: block;
      max-width: 96px;
      height: var(--pr-h-sm);
      font: 600 10.5px / 1 var(--pr-font);
      letter-spacing: 0.06em;
    }
    .key {
      width: 100%;
      height: 100%;
      padding: 0 8px;
      overflow: hidden;
      font: inherit;
      letter-spacing: inherit;
      text-overflow: ellipsis;
      white-space: nowrap;
    }
    .panel {
      display: grid;
      grid-template-columns: minmax(0, 1fr);
      gap: var(--pr-space-1);
    }
    .pr-popover {
      position: absolute;
      top: calc(100% + 4px);
      left: 0;
      width: 260px;
      padding: var(--pr-space-3);
      box-shadow: 0 16px 40px rgb(0 0 0 / 0.5);
      &.upward {
        top: auto;
        bottom: calc(100% + 4px);
      }
    }
    .pr-sheet {
      padding: var(--pr-space-3) var(--pr-space-3)
        calc(var(--pr-space-3) + env(safe-area-inset-bottom));
    }
    .row {
      display: flex;
      gap: var(--pr-space-1);
    }
    .name {
      flex: 1;
      min-width: 0;
      justify-content: flex-start;
      overflow: hidden;
      text-overflow: ellipsis;
      white-space: nowrap;
    }
    .pr-input.name {
      width: 0;
      height: var(--pr-h-sm);
    }
    .hint {
      margin: 0;
      color: var(--pr-text-3);
      font-size: 12px;
    }
  `,
  imports: [TPipe, Dismiss, Sheet],
})
export class FxSaved {
  protected readonly PHONE = PHONE;
  protected readonly fx = inject(FxService);
  /** The chain the chains saved are put on and kept from. */
  readonly chain = input.required<FxChainId>();
  protected readonly open = signal(false);
  /** Open upwards from a key in the lower half of the window. */
  protected readonly upward = signal(false);
  protected readonly sheet = viewChild.required(Sheet);
  private readonly host: HTMLElement = inject(ElementRef).nativeElement;

  /** The chain saved put on the chain last, if it is still kept. */
  protected readonly held = computed(() => {
    const id = this.fx.saved(this.chain());
    return this.fx.savedChains().find((c) => c.id === id) ?? null;
  });

  constructor() {
    overlay(this.open, () => this.sheet().close());
  }

  protected toggle() {
    if (this.open()) {
      this.sheet().close();
      return;
    }
    this.upward.set(this.host.getBoundingClientRect().top > window.innerHeight / 2);
    this.open.set(true);
  }

  protected async load(id: number) {
    if (await this.fx.loadChain(this.chain(), id)) this.sheet().close();
  }

  protected async save(name: string) {
    if (!name.trim()) return;
    if (await this.fx.saveChain(this.chain(), name)) this.sheet().close();
  }
}

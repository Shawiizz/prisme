import { Component, computed, inject, input } from '@angular/core';
import { TPipe } from '../../core/i18n/t.pipe';
import { EngineService } from '../../core/services/engine.service';
import { PreferencesService } from '../../core/services/preferences.service';
import { SettingsService } from '../../core/services/settings.service';
import { deckLetter } from '../../shared/time';
import { Choice, ConnectionChoice, ConnectionSet, ConnectionSwitch } from './connection-set';
import { SIGNALS } from './connections-model';
import { RecordScope } from './record-scope';
import type { Rpm } from '../../core/models/backend';

/** What comes into a deck: the signal of its record, which record it is, how fast it turns, what
 * the deck does when it ends. */
@Component({
  selector: 'app-deck-drawer',
  imports: [ConnectionChoice, ConnectionSet, ConnectionSwitch, RecordScope, TPipe],
  template: `
    <app-connection-set [name]="'Record signal' | t">
      <span class="signal">
        <span class="pr-sig" [class]="signal().mark"></span>{{ signal().label() }}
      </span>
      <app-record-scope below [deck]="deck()" />
    </app-connection-set>
    @if (layeredOn() !== null) {
      <app-connection-set [name]="'Record' | t">
        <span class="shared">{{ 'That of deck {deck}' | t: { deck: layeredLetter() } }}</span>
      </app-connection-set>
    } @else {
      <app-connection-set [name]="'Record' | t">
        <select class="pr-select" [attr.aria-label]="'Record' | t" (change)="setRecord($event)">
          @for (maker of audio.makers(); track maker.name) {
            <optgroup [label]="maker.name">
              @for (record of maker.records; track record.name) {
                <option [value]="record.sides[0].id" [selected]="record === current()">
                  {{ record.name }}
                  @if (!record.sides[0].verified) {
                    ({{ 'not verified' | t }})
                  }
                </option>
              }
            </optgroup>
          }
        </select>
      </app-connection-set>
      @if (sides().length > 1) {
        <app-connection-choice
          [name]="'Side' | t"
          [choices]="sides()"
          [value]="settings().timecode"
          (chosen)="engine.setTimecode(deck(), $event)"
        />
      }
    }
    <app-connection-choice
      [name]="'Record speed' | t"
      [choices]="speeds"
      [value]="settings().rpm"
      (chosen)="engine.setVinyl(deck(), { setting: 'rpm', value: $event })"
    />
    <app-connection-set [name]="'Lead-in (s)' | t">
      <input
        class="pr-input"
        type="number"
        min="0"
        step="0.5"
        [attr.aria-label]="'Lead-in (s)' | t"
        [title]="'Where the track starts on the record' | t"
        [value]="settings().leadInS ?? ''"
        [placeholder]="recordLeadIn()"
        (change)="setLeadIn($event)"
      />
    </app-connection-set>
    <app-connection-switch
      [name]="'Swap left / right' | t"
      [checked]="settings().swapChannels"
      (toggled)="engine.setVinylSwap(deck(), $event)"
    />
    @if (crossed()) {
      <p class="crossed">
        {{
          'The record has been playing backwards for a while: if the platter turns forwards, the left and right cables are crossed.'
            | t
        }}
      </p>
    }
    <app-connection-switch
      [name]="'Play on past the end of the record' | t"
      [checked]="preferences.dj().playOnPastEnd"
      (toggled)="preferences.set('playOnPastEnd', $event)"
    />
  `,
  styles: `
    :host {
      display: block;
    }
    .signal {
      display: inline-flex;
      align-items: center;
      gap: var(--pr-space-2);
    }
    .shared {
      color: var(--pr-text-2);
    }
    .pr-select {
      max-width: 220px;
    }
    .pr-input {
      width: 88px;
    }
    .crossed {
      margin: 0;
      padding: var(--pr-space-3) var(--pr-space-4);
      font-size: var(--pr-size-small);
      color: var(--pr-warn);
      border-bottom: 1px solid var(--pr-line);
    }
  `,
})
export class DeckDrawer {
  readonly deck = input.required<number>();

  protected readonly engine = inject(EngineService);
  protected readonly audio = inject(SettingsService);
  protected readonly preferences = inject(PreferencesService);

  protected readonly settings = computed(() => this.engine.decks()[this.deck()]);
  protected readonly signal = computed(
    () => SIGNALS[this.engine.deckStatus(this.deck())?.vinyl.signal ?? 'none'],
  );
  /** The deck that takes the same record, chosen there. */
  protected readonly layeredOn = computed(() => this.settings().layeredOn);
  protected readonly layeredLetter = computed(() => deckLetter(this.layeredOn() ?? 0));
  protected readonly current = computed(() => {
    const id = this.settings().timecode;
    const records = this.audio.makers().flatMap((m) => m.records);
    return records.find((r) => r.sides.some((s) => s.id === id)) ?? null;
  });
  protected readonly sides = computed<Choice<string>[]>(() =>
    (this.current()?.sides ?? []).map((side) => ({ id: side.id, label: side.side ?? '' })),
  );
  /** Where the track starts on the record when no lead-in is chosen, at its speed. */
  protected readonly recordLeadIn = computed(() =>
    String(Math.round(this.settings().recordLeadInS * 10) / 10),
  );
  /** The record has read backwards at play speed for a while: crossed channels? */
  protected readonly crossed = computed(
    () => this.engine.deckStatus(this.deck())?.vinyl.crossed ?? false,
  );
  protected readonly speeds: Choice<Rpm>[] = [
    { id: '33', label: '33' },
    { id: '45', label: '45' },
  ];

  protected setRecord(event: Event) {
    const record = (event.target as HTMLSelectElement).value;
    void this.engine.call('set_record', { deck: this.deck(), record });
  }

  /** Emptied, the record's own lead-in again; the backend refuses one before the record. */
  protected setLeadIn(event: Event) {
    const value = (event.target as HTMLInputElement).value.trim();
    const seconds = Number(value);
    if (value === '') void this.engine.setVinyl(this.deck(), { setting: 'leadIn', value: null });
    else if (Number.isFinite(seconds)) {
      void this.engine.setVinyl(this.deck(), { setting: 'leadIn', value: seconds });
    }
  }
}

import { Component, computed, effect, inject, input, signal } from '@angular/core';
import { errorText } from '../../core/errors';
import { locale, t } from '../../core/i18n/i18n';
import { TPipe } from '../../core/i18n/t.pipe';
import { BACKEND_NAMES } from '../../core/models/audio';
import { RigService } from '../../core/services/rig.service';
import { SettingsService } from '../../core/services/settings.service';
import { decimal } from '../../shared/time';
import { Choice, ConnectionChoice, ConnectionSet } from './connection-set';
import { Reactivity, reactivitySteps } from './connections-device';
import type {
  AudioBackend,
  DeviceKey,
  DeviceSettings,
  LatencyChannels,
} from '../../core/models/backend';

const REACTIVITY: Record<Reactivity, () => string> = {
  fast: () => t('Fast'),
  balanced: () => t('Balanced'),
  stable: () => t('Stable'),
};

/** `1, 2, … n` */
function numbers(n: number): number[] {
  return Array.from({ length: n }, (_, i) => i + 1);
}

/** What a sound card offers to choose: the driver it is reached by and how quickly it answers,
 * how long the sound takes from an output to an input; for a controller, how it works with the
 * table. */
@Component({
  selector: 'app-device-drawer',
  imports: [ConnectionChoice, ConnectionSet, TPipe],
  templateUrl: './device-drawer.html',
  styleUrl: './device-drawer.scss',
})
export class DeviceDrawer {
  readonly device = input.required<DeviceKey>();

  private readonly rig = inject(RigService);
  private readonly audio = inject(SettingsService);

  protected readonly names = BACKEND_NAMES;
  protected readonly settings = signal<DeviceSettings | null>(null);
  protected readonly error = signal<string | null>(null);
  private asked = 0;

  protected readonly drivers = computed<Choice<AudioBackend | null>[]>(() => [
    { id: null, label: t('Auto') },
    ...(this.settings()?.drivers ?? []).map((d) => ({
      id: d.backend,
      label: BACKEND_NAMES[d.backend],
    })),
  ]);
  /** The driver in use, said while the DJ leaves the choice to Prisme. */
  protected readonly chosenFor = computed(() => {
    const settings = this.settings();
    return settings && !settings.driver && settings.inUse
      ? t('Chosen for you · {driver}', { driver: BACKEND_NAMES[settings.inUse] })
      : null;
  });
  protected readonly periods = computed<Choice<number | null>[]>(() => [
    { id: null, label: t('Auto') },
    ...reactivitySteps(this.settings()?.bufferSizes ?? []).map((step) => ({
      id: step.size.frames,
      label: REACTIVITY[step.kind](),
    })),
  ]);
  /** How long the period chosen lasts. */
  protected readonly period = computed(() => {
    const settings = this.settings();
    const size = settings?.bufferSizes.find((s) => s.frames === settings.bufferFrames);
    return size ? `${decimal(size.ms, 1)} ms` : null;
  });
  protected readonly rate = computed(() => {
    const rate = this.settings()?.sampleRate;
    return rate ? `${rate.toLocaleString(locale())} Hz` : null;
  });

  /** A round trip needs a cable from an output of the card to one of its inputs. */
  protected readonly measurable = computed(() => {
    const settings = this.settings();
    return !!settings && settings.present && settings.inputs > 0 && settings.outputs > 0;
  });
  private readonly channels = signal<LatencyChannels>({ outputs: 2, inputs: 2 });
  protected readonly outputs = computed(() => numbers(this.channels().outputs));
  protected readonly inputs = computed(() => numbers(this.channels().inputs));
  protected readonly output = signal(1);
  protected readonly input = signal(1);
  protected readonly latency = signal<'measuring' | { ms: number } | { error: string } | null>(
    null,
  );

  constructor() {
    // asked again as the rig changes: another driver offers other periods
    effect(() => {
      const device = this.device();
      this.rig.schematic();
      const ask = ++this.asked;
      this.rig.device(device).then(
        (settings) => {
          if (ask !== this.asked) return;
          this.settings.set(settings);
          this.error.set(null);
        },
        (e) => ask === this.asked && this.error.set(errorText(e)),
      );
    });
    effect(() => {
      this.audio.info();
      this.audio.latencyChannels().then(
        (channels) => this.channels.set(channels),
        (e) => this.error.set(errorText(e)),
      );
    });
  }

  protected setDriver(driver: AudioBackend | null) {
    void this.rig.setDriver(this.device(), driver);
  }

  protected setPeriod(frames: number | null) {
    void this.rig.setBuffer(this.device(), frames);
  }

  protected setOutput(event: Event) {
    this.output.set(Number((event.target as HTMLSelectElement).value));
  }

  protected setInput(event: Event) {
    this.input.set(Number((event.target as HTMLSelectElement).value));
  }

  protected async measure() {
    this.latency.set('measuring');
    try {
      this.latency.set({ ms: await this.audio.measureLatency(this.output(), this.input()) });
    } catch (e) {
      this.latency.set({ error: errorText(e) });
    }
  }

  protected ms(ms: number): string {
    return `${decimal(ms, 1)} ms`;
  }
}

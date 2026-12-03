import {
  Component,
  ElementRef,
  OnInit,
  afterRenderEffect,
  computed,
  effect,
  inject,
  linkedSignal,
  signal,
  untracked,
  viewChild,
} from '@angular/core';
import { getVersion } from '@tauri-apps/api/app';
import { open } from '@tauri-apps/plugin-dialog';
import { SettingsService } from '../../core/services/settings.service';
import { EngineService } from '../../core/services/engine.service';
import { PreferencesService } from '../../core/services/preferences.service';
import { MixerService } from '../../core/services/mixer.service';
import { UpdateService } from '../../core/services/update.service';
import { StemsService } from '../../core/services/stems.service';
import { LibraryService } from '../../core/services/library.service';
import { NavigationService, SettingsCategory } from '../../core/services/navigation.service';
import { BACKEND_NAMES } from '../../core/models/audio';
import type { Settings } from '../../core/services/preferences.service';
import { LANGUAGES, language, t } from '../../core/i18n/i18n';
import { TPipe } from '../../core/i18n/t.pipe';
import { TurntablePanel } from '../turntables/turntable-panel';
import { ControllersSettings } from '../controllers/controllers-settings';
import { ShortcutsSettings } from '../shortcuts/shortcuts-settings';
import { ANDROID, PHONE } from '../../core/platform';
import { ScreensService, numbered } from '../../core/services/screens.service';
import { SETTINGS_PAGES, SETTING_BY_ID } from './settings-catalog';
import { SettingsSearch } from './settings-search';
import { SettingControl, SettingRow } from './setting-row';
import { SettingsIcon } from './settings-icon';
import { decimal } from '../../shared/time';
import { megabytes, percent } from '../../shared/readout';
import { errorText } from '../../core/errors';
import { Dismiss, overlay } from '../../shared/overlay';
import { Serial } from '../../shared/serial';
import type {
  AudioBackend,
  AudioChange,
  AudioDevice,
  AudioDraft,
  AudioSettings,
  DecksLayout,
  DeviceChoice,
  InputChannels,
  LatencyChannels,
  LiveSource,
  MixMode,
  ModelId,
  OutputNote,
  QuantizeStep,
  Theme,
} from '../../core/models/backend';

/** `1, 2, … n` */
function numbers(n: number): number[] {
  return Array.from({ length: n }, (_, i) => i + 1);
}

/** A choice of input channels as the value of an option. */
function inputKey(input: InputChannels | null): string {
  return input ? `${input.stereo ? 'pair' : 'one'}${input.first}` : '';
}

/**
 * The settings: a sidebar of pages with a search over every setting, the page or the
 * results as rows grouped in cards. Most settings apply at once; those that restart the
 * audio or the interface wait in a bar until applied, and the window does not close
 * over them. On a phone, a page of its settings screen (`app-phone-settings`).
 */
/** The room the map of the screens takes at most (CSS px). */
const SCREEN_MAP_PX = { width: 220, height: 110 };

@Component({
  selector: 'app-settings-dialog',
  templateUrl: './settings-dialog.html',
  styleUrls: ['./settings-dialog.scss', './settings-dialog.phone.scss'],
  imports: [
    TPipe,
    TurntablePanel,
    ControllersSettings,
    SettingsIcon,
    ShortcutsSettings,
    Dismiss,
    SettingRow,
    SettingControl,
  ],
  providers: [SettingsSearch],
})
export class SettingsDialog implements OnInit {
  protected readonly service = inject(SettingsService);
  protected readonly engine = inject(EngineService);
  protected readonly preferences = inject(PreferencesService);
  protected readonly mixer = inject(MixerService);
  protected readonly updates = inject(UpdateService);
  protected readonly stems = inject(StemsService);
  protected readonly library = inject(LibraryService);
  private readonly navigation = inject(NavigationService);
  protected readonly screens = inject(ScreensService);
  protected readonly search = inject(SettingsSearch);

  protected readonly pages = SETTINGS_PAGES;
  /** The screen the decks are on in a window of their own, if any. */
  protected readonly decksScreen = computed(() => this.preferences.ui().decksScreen);
  /** That screen not plugged in. */
  protected readonly decksScreenGone = computed(() => {
    const chosen = this.decksScreen();
    const screens = this.screens.screens();
    return chosen !== null && screens.length > 0 && !screens.some((s) => s.id === chosen);
  });
  /** The screens as the system lays them out, drawn in [`SCREEN_MAP_PX`] at most. */
  protected readonly screenMap = computed(() => {
    const screens = this.screens.screens();
    if (screens.length === 0) return { width: 0, height: 0, boxes: [] };
    const left = Math.min(...screens.map((s) => s.x));
    const top = Math.min(...screens.map((s) => s.y));
    const right = Math.max(...screens.map((s) => s.x + s.width));
    const bottom = Math.max(...screens.map((s) => s.y + s.height));
    const scale = Math.min(
      SCREEN_MAP_PX.width / (right - left),
      SCREEN_MAP_PX.height / (bottom - top),
    );
    const at = (v: number) => Math.round(v * scale);
    return {
      width: at(right - left),
      height: at(bottom - top),
      boxes: numbered(screens).map(({ screen, number }) => ({
        screen,
        number,
        left: at(screen.x - left),
        top: at(screen.y - top),
        // apart by a line, as the system draws them
        width: at(screen.width) - 2,
        height: at(screen.height) - 2,
      })),
    };
  });
  /** On a phone the head's button goes back to the pages, and there is no screen below. */
  protected readonly PHONE = PHONE;
  protected readonly ANDROID = ANDROID;
  protected readonly languages = LANGUAGES;
  protected readonly themes: { id: Theme; label: () => string }[] = [
    { id: 'dark', label: () => t('Dark') },
    { id: 'light', label: () => t('Light') },
    { id: 'contrast', label: () => t('Contrast') },
    { id: 'system', label: () => t('System') },
  ];
  protected readonly decksLayouts: readonly { id: DecksLayout; label: () => string }[] = [
    { id: 'auto', label: () => t('Automatic') },
    { id: 'stage', label: () => t('Controller') },
    { id: 'lanes', label: () => t('Lanes') },
  ];
  protected readonly decks = this.engine.deckIndexes;
  /** What the settings offer where there are a few values. */
  protected readonly choices = this.preferences.choices;
  protected readonly BACKEND_NAMES = BACKEND_NAMES;

  protected readonly category = computed(() => this.navigation.settings()?.category ?? 'audio');
  protected readonly page = computed(
    () => this.pages.find((p) => p.id === this.category()) ?? this.pages[0],
  );

  private readonly body = viewChild.required<ElementRef<HTMLElement>>('body');

  protected readonly language = language;
  /** The audio settings drafted, as the backend shapes them. */
  private readonly drafted = signal<AudioDraft | null>(null);
  protected readonly draft = computed(() => this.drafted()?.draft ?? null);
  /** The mixer drafted: the one in use until another is chosen. */
  protected readonly mixMode = linkedSignal<MixMode>(() => this.mixer.mode());
  /** The changes of the draft, each made to the draft the one before left. */
  protected readonly drafting = new Serial();
  protected readonly dj = this.preferences.dj;
  /** What the backend keeps of the DJ's preferences as the actions change them. */
  protected readonly quantize = computed(() => this.engine.told().quantize);
  protected readonly quantizeSteps: { value: QuantizeStep; label: string }[] = [
    { value: 'beat', label: '1' },
    { value: 'half', label: '1/2' },
    { value: 'quarter', label: '1/4' },
    { value: 'eighth', label: '1/8' },
  ];
  protected readonly pitchRange = computed(() => this.engine.told().pitchRange);
  /** The pairs the headphones can take on the running device, with the one chosen. */
  protected readonly headphonesPairs = computed(() => this.mixer.routing().headphonesChoices);
  /** What the choice of the headphones does, and where they are heard on the running device. */
  protected readonly headphonesHelp = computed(() => {
    const described = SETTING_BY_ID.get('mixing.headphones')!.description();
    const help = this.mixer.internal()
      ? described
      : `${described} ${t('With an external mixer, only the preview plays there, on a pair no deck uses; Automatic takes the pair after the decks’ on an ASIO interface.')}`;
    return withNote(help, this.mixer.routing().headphonesNote);
  });
  /** The pairs the booth can take on the running device (the master has 1-2, the headphones
   * theirs), with the one chosen. */
  protected readonly boothPairs = computed(() => this.mixer.routing().boothChoices);
  protected readonly boothHelp = computed(() =>
    withNote(SETTING_BY_ID.get('mixing.booth')!.description(), this.mixer.routing().boothNote),
  );
  protected readonly micChoices = computed(() => this.mixer.mic().choices);
  protected readonly auxChoices = computed(() => this.mixer.aux().choices);
  protected readonly micHelp = computed(() => this.liveHelp('mic', 'mixing.mic'));
  protected readonly auxHelp = computed(() => this.liveHelp('aux', 'mixing.aux'));
  protected readonly inputKey = inputKey;
  protected readonly writeTags = computed(() => this.preferences.library().writeTags);
  protected readonly replaceTags = computed(() => this.preferences.library().replaceTags);
  protected readonly pauseWhilePlaying = computed(
    () => this.preferences.library().pauseWhilePlaying,
  );
  protected readonly separateOnLoad = computed(() => this.stems.state().onLoad);
  /** The setting each separation model is listed under. */
  protected readonly MODEL_SETTINGS: Record<ModelId, string> = {
    vocals: 'library.stemsModel',
    'drums-bass': 'library.stemsDrumsBass',
    'four-fast': 'library.stemsFour',
  };
  protected readonly busy = signal(false);
  protected readonly error = signal<string | null>(null);
  protected readonly diagnosticsSaved = signal(false);
  protected readonly version = signal('');
  /** The bar of pending changes flashes when the window is asked to close over it. */
  protected readonly nudged = signal(false);

  /** The devices of the driver chosen in the draft: the audio restarting meanwhile lists
   * those of the saved one, which must not stand in for them. */
  private readonly devices = computed(() =>
    this.service.devicesBackend() === this.draft()?.backend ? this.service.devices() : [],
  );
  protected readonly outputs = computed(() => this.devices().filter((d) => d.kind === 'output'));
  protected readonly inputs = computed(() => this.devices().filter((d) => d.kind === 'input'));
  private readonly draftBackend = computed(() => this.draft()?.backend);
  /** The devices of the drafted driver listed as the window opens, as another driver is
   * drafted and as the audio moves (a card plugged in, the audio restarted). */
  private readonly listDraftDevices = effect(() => {
    const backend = this.draftBackend();
    this.service.info();
    if (backend) this.saved(this.service.loadDevices(backend));
  });
  /** One device for the outputs and, if the turntables are on it, the inputs: an ASIO driver,
   * a USB card Prisme drives itself. */
  protected readonly oneDevice = computed(
    () =>
      this.service.backends().find((b) => b.backend === this.draft()?.backend)?.oneDevice ?? false,
  );
  protected readonly driverLabel = computed(() =>
    this.draft()?.backend === 'usb' ? t('USB sound card') : t('ASIO driver'),
  );
  protected readonly firstDriverLabel = computed(() =>
    this.draft()?.backend === 'usb' ? t('The first plugged in') : t('Default driver'),
  );
  /** The output and the input a latency measurement joins, from 1. */
  protected readonly latencyOutput = signal(1);
  protected readonly latencyInput = signal(1);
  protected readonly latency = signal<'measuring' | { ms: number } | { error: string } | null>(
    null,
  );
  private readonly latencyChannels = signal<LatencyChannels>({ outputs: 2, inputs: 2 });
  protected readonly latencyOutputs = computed(() => numbers(this.latencyChannels().outputs));
  protected readonly latencyInputs = computed(() => numbers(this.latencyChannels().inputs));
  /** Buffer sizes the chosen output's driver accepts. */
  protected readonly bufferSizes = computed(() => this.drafted()?.bufferSizes ?? []);

  /** The draft started from the saved settings, and again as they change while the window is
   * open (a new sound card used): one holding changes of its own keeps them, weighed against
   * the settings saved now. */
  private readonly followSaved = effect(() => {
    const settings = this.service.settings();
    untracked(() => {
      const drafted = this.drafted();
      void this.redraft(drafted?.changed ? drafted.draft : settings);
    });
  });

  /** What waits for Apply: the audio restarts, or the mixer changes. */
  protected readonly pending = computed(
    () => !!this.drafted()?.changed || this.mixMode() !== this.mixer.mode(),
  );

  constructor() {
    // what opens it answers the back gesture
    overlay(
      () => true,
      () => this.requestClose(),
      { back: false },
    );
    afterRenderEffect(() => {
      const setting = this.navigation.settings()?.setting;
      if (!setting) return;
      const row = this.body().nativeElement.querySelector(`[data-setting="${setting}"]`);
      row?.scrollIntoView({ block: 'center' });
      this.search.pointed.set(setting);
    });
  }

  async ngOnInit() {
    this.saved(this.service.loadBackends());
    if (!PHONE) this.saved(this.screens.look());
    this.version.set(await getVersion().catch(() => ''));
  }

  /** The channels a latency measurement can join, read as the window opens and as the audio
   * moves. */
  private readonly readLatencyChannels = effect(() => {
    this.service.info();
    this.service.latencyChannels().then(
      (channels) => this.latencyChannels.set(channels),
      (e) => this.error.set(errorText(e)),
    );
  });

  /** Shows a page (and leaves the search). */
  go(category: SettingsCategory) {
    this.search.query.set('');
    this.navigation.openSettings(category);
    this.body().nativeElement.scrollTop = 0;
  }

  /** Escape empties the search first, then closes. */
  clearSearch(event: Event) {
    if (!this.search.query()) return;
    event.stopPropagation();
    this.search.query.set('');
  }

  /** Whether a page shows: the current one, or any page with something found. */
  shows(category: SettingsCategory): boolean {
    const found = this.search.found();
    if (!found) return this.category() === category;
    return found.pages.has(category) || found.holding.has(category);
  }

  pageLabel(category: SettingsCategory): string {
    return this.pages.find((p) => p.id === category)?.label() ?? '';
  }

  /** Closes, unless changes wait for Apply: then their bar flashes. */
  requestClose() {
    if (this.pending()) {
      this.nudged.set(false);
      requestAnimationFrame(() => this.nudged.set(true));
      return;
    }
    this.navigation.closeSettings();
  }

  /** The draft with `change`, as the backend shapes it: made to the draft the change before
   * left. */
  change(change: AudioChange): Promise<void> {
    return this.drafting.run(async () => {
      const draft = this.draft();
      if (draft) await this.shape(draft, change);
    });
  }

  /** The draft started again from `settings`, as the backend shapes it. */
  private redraft(settings: AudioSettings): Promise<void> {
    return this.drafting.run(() => this.shape(settings, null));
  }

  /** `draft` with `change` as the backend shapes it, drafted: what failed shown. */
  private async shape(draft: AudioSettings, change: AudioChange | null) {
    try {
      this.drafted.set(await this.service.shapeDraft(draft, change));
    } catch (e) {
      this.error.set(errorText(e));
    }
  }

  set<K extends keyof Settings>(setting: K, value: Settings[K]) {
    this.saved(this.preferences.set(setting, value));
  }

  /** The decks on the screen `name`, or back in the main window. */
  putDecksOn(name: string | null) {
    this.saved(this.screens.putDecksOn(name));
  }

  /** Asks for another music folder; nothing if cancelled. */
  async chooseMusicFolder() {
    const path = await open({ directory: true, title: t('Music folder') });
    if (path) this.saved(this.library.setRoot(path));
  }

  /** Back to the system's music folder. */
  systemMusicFolder() {
    this.saved(this.library.setRoot(null));
  }

  /** A preference saving, or a list read: what fails is told under the page. */
  private saved(saving: Promise<void>) {
    saving.catch((e) => this.error.set(errorText(e)));
  }

  /** Another number of decks is another engine: the audio starts again with it. */
  async setDeckCount(deckCount: number) {
    try {
      await this.preferences.set('deckCount', deckCount);
    } catch (e) {
      this.engine.error.set(errorText(e));
    }
  }

  protected readonly percent = percent;
  protected readonly megabytes = megabytes;

  setBooth(value: string) {
    this.mixer.setBooth(value === '' ? null : Number(value));
  }

  /** `Input 5`, `Inputs 5-6` */
  inputLabel(input: InputChannels): string {
    const n = input.first + 1;
    return input.stereo ? t('Inputs {a}-{b}', { a: n, b: n + 1 }) : t('Input {n}', { n });
  }

  setLiveInput(source: LiveSource, key: string) {
    const choices = source === 'mic' ? this.micChoices() : this.auxChoices();
    this.mixer.setLiveInput(source, choices.find((c) => inputKey(c) === key) ?? null);
  }

  /** What a live source does, and why it is not heard on the running device. */
  private liveHelp(source: LiveSource, setting: string): string {
    const help = SETTING_BY_ID.get(setting)!.description();
    switch (this.mixer.live(source)().note) {
      case 'notOnDevice':
        return `${help} ${t('Not on this device.')}`;
      case 'turntablesTakeAll':
        return `${help} ${t('The turntables take every input of this device.')}`;
      case null:
        return help;
    }
  }

  setHeadphones(value: string) {
    this.mixer.setHeadphones(
      value === 'auto' || value === 'off'
        ? { kind: value }
        : { kind: 'pair', first: Number(value) },
    );
  }

  protected readonly stemsFast = computed(() => this.preferences.library().stemsFast);

  /** Another backend has other devices: start again from its defaults (listed as it is
   * drafted, see `listDraftDevices`). */
  setBackend(backend: AudioBackend) {
    void this.change({ setting: 'backend', value: backend });
  }

  /** Plays clicks on the output chosen and times their return on the input chosen. */
  async measureLatency() {
    this.latency.set('measuring');
    try {
      const ms = await this.service.measureLatency(this.latencyOutput(), this.latencyInput());
      this.latency.set({ ms });
    } catch (e) {
      this.latency.set({ error: errorText(e) });
    }
  }

  /** `12.3 ms` */
  latencyLabel(ms: number): string {
    return `${decimal(ms, 1)} ms`;
  }

  /** Restarts the audio if its settings changed. */
  async apply() {
    this.busy.set(true);
    this.error.set(null);
    try {
      await this.drafting.settled();
      const d = this.draft();
      if (!d) return;
      await this.service.apply(d, this.mixMode());
      await this.redraft(d);
    } catch (e) {
      this.error.set(errorText(e));
    } finally {
      this.busy.set(false);
    }
  }

  async discard() {
    this.error.set(null);
    await this.drafting.settled();
    this.mixMode.set(this.mixer.mode());
    await this.redraft(this.service.settings());
  }

  async saveDiagnostics() {
    try {
      this.diagnosticsSaved.set(await this.service.saveDiagnostics());
    } catch (e) {
      this.error.set(errorText(e));
    }
  }

  /** Select value -> setting (empty string = default / none). */
  orNull(v: string): string | null {
    return v === '' ? null : v;
  }

  /** The device of `devices` a select gives the id of, or none (an empty value). */
  protected chosen(devices: AudioDevice[], id: string): DeviceChoice | null {
    const device = devices.find((d) => d.id === id);
    return device ? { id: device.id, name: device.name } : null;
  }

  bufferLabel(size: AudioDevice['bufferSizes'][number]): string {
    return t('{frames} samples · {ms} ms', { frames: size.frames, ms: decimal(size.ms, 1) });
  }
}

/** `help`, and where the output is heard on the running device, or why not. */
function withNote(help: string, note: OutputNote | null): string {
  switch (note?.kind) {
    case undefined:
      return help;
    case 'on':
      return `${help} ${t('Now on outputs {a}-{b}.', { a: note.first + 1, b: note.first + 2 })}`;
    case 'notHeard':
      return `${help} ${t('Not heard on this device.')}`;
    case 'takenByHeadphones':
      return `${help} ${t('Not heard: the headphones are on outputs {a}-{b}.', { a: note.first + 1, b: note.first + 2 })}`;
    case 'notOnDevice':
      return `${help} ${t('Not on this device.')}`;
  }
}

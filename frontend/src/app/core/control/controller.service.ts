import { Injectable, computed, inject, signal } from '@angular/core';
import { invoke } from '@tauri-apps/api/core';
import { save } from '@tauri-apps/plugin-dialog';
import { listen } from '@tauri-apps/api/event';
import { StepEncoding } from '../models/controllers';
import { AnswerKeys, EngineService } from '../services/engine.service';
import { ControlService } from './control.service';
import { attempt } from '../errors';
import { t } from '../i18n/i18n';
import { Notice, NoticeService } from '../../shared/notice/notice';
import { NavigationService } from '../services/navigation.service';
import { PreferencesService } from '../services/preferences.service';
import { RigService } from '../services/rig.service';
import { deckLetter } from '../../shared/time';
import type {
  Controller,
  ControllerCabled,
  ControllerMapping,
  Opened,
  PluggedIn,
  RigCable,
  Schematic,
  UiAction,
} from '../models/backend';

/** The action closing what is open, a question answered no. */
const CLOSE = 'general.close';

/** Whether a cable goes from the controller `model` to anything. */
function isCabled({ nodes }: Schematic, model: string): boolean {
  return nodes.some(
    ({ device, ports }) =>
      device?.controller?.model === model &&
      ports.some(
        ({ end, state }) =>
          end.flow === 'source' && end.source.kind === 'control' && state !== 'free',
      ),
  );
}

/** What `cables` join a controller to, of `decks` decks in use. */
function cabledTo(cables: readonly RigCable[], decks: number): string {
  const has = (kind: string) =>
    cables.some(({ from, to }) => from.kind === kind || to.kind === kind);
  const letters = cables.flatMap(({ to }) =>
    to.kind === 'deck' && to.deck < decks ? [deckLetter(to.deck)] : [],
  );
  const parts = [
    letters.length > 0 && t('Decks {decks}', { decks: letters.join(', ') }),
    has('mixer') && t('Mixing'),
    has('master') && t('Speakers'),
    has('headphones') && t('Headphones'),
  ];
  return parts.filter(Boolean).join(' · ');
}

/**
 * Controllers, MIDI and HID, as the backend shows them (`controls.controllers`): it performs
 * what their controls drive and lights them; the actions the app performs (its windows, the
 * focus of its search) it is told of (`ui-action`), and of the library's actions done and the
 * settings moved (`action-done`), to bring the library into sight or show the setting. A
 * control is mapped by moving it (learn).
 */
@Injectable({ providedIn: 'root' })
export class ControllerService {
  private readonly controls = inject(ControlService);
  private readonly engine = inject(EngineService);
  private readonly notices = inject(NoticeService);
  private readonly navigation = inject(NavigationService);
  private readonly preferences = inject(PreferencesService);
  private readonly rig = inject(RigService);

  private readonly told = computed(() => this.engine.told().controllers);
  readonly controllers = computed(() => this.told().controllers);
  /** A controller is open: controls can be learnt. */
  readonly canLearn = computed(() => this.told().canLearn);
  readonly profiles = computed(() => this.told().profiles);
  /** What drives what, by action and by controller. */
  readonly mappings = computed(() => this.told().mapped);
  readonly clockOutput = computed(() => this.told().clockOutput);
  /** The control waiting for a move on the controller. */
  readonly learning = computed(() => this.told().learning);
  /** MIDI outputs, for the clock (`look`). */
  readonly outputs = signal<string[]>([]);

  async start() {
    await listen<UiAction>('ui-action', ({ payload }) =>
      this.controls.act(payload.target, payload.value),
    );
    await listen<unknown>(
      'action-failed',
      ({ payload }) =>
        void this.engine.failed(payload, undefined, (action) => this.answering(action)),
    );
    // the library's actions done, whoever asked: the library brought into sight, or left; a
    // setting a controller moved: shown
    await listen<string>('action-done', ({ payload }) => this.navigation.done(payload));
    // plugged back in, or let go by the program that held it: it plays, its lights off
    await listen<Opened>('controller-opened', ({ payload: { model } }) =>
      this.showConnected(model),
    );
    await listen<PluggedIn>('controller-plugged', ({ payload }) => this.pluggedIn(payload));
    await listen('controllers-cabled', () => this.showCabled());
    const waiting = await invoke<string[]>('waiting_controllers');
    if (waiting.length) this.showWaiting(waiting.join(', '));
    // those met while the page was coming up
    await this.showCabled();
  }

  /** The named keys of the controllers in use answering a question about `action`: one driving
   * it, and one closing what is open (aimed at it, or a shift let go alone on it). */
  private answering(action: string): AnswerKeys {
    const mappings = this.mappings().flatMap((m) => m.devices.flatMap((d) => d.mappings));
    const named = (answers: (m: ControllerMapping) => boolean) =>
      mappings.find((m) => m.name && answers(m))?.name ?? undefined;
    return {
      yes: named((m) => m.target === action),
      no: named((m) => m.target === CLOSE || m.alone === CLOSE),
    };
  }

  /** A controller plugged in: one Prisme knows plays at once, with its lights; any other is
   * offered, until the DJ chooses not to use it. */
  private pluggedIn({ kind, device, model }: PluggedIn) {
    if (kind === 'waiting') {
      this.showWaiting(model);
      return;
    }
    if (kind === 'opened') {
      this.showConnected(model, [
        { label: t('Do not use it'), run: () => this.setEnabled(device, false) },
      ]);
      return;
    }
    this.notices.show({
      text: t('New controller: {model}', { model }),
      detail: t('Not a model Prisme knows yet: set up its controls by learning them.'),
      actions: [
        {
          label: t('Set up'),
          run: async () => {
            await this.setEnabled(device, true);
            this.navigation.openSettings('controllers');
          },
        },
        {
          label: t('Ignore'),
          run: () => this.run(() => invoke('decline_controller', { name: device })),
        },
      ],
    });
  }

  /** `model` opened, ready if it is cabled to something, else to be cabled; a new one may be let
   * go at once (`actions`). */
  private showConnected(model: string, actions: Notice['actions'] = []) {
    const cabled = isCabled(this.engine.told().rig, model);
    this.notices.show({
      text: t('{model} connected', { model }),
      ...(cabled
        ? { detail: t('Ready to play'), actions }
        : { actions: [...this.toConnections(), ...actions] }),
    });
  }

  /** The key to the connections, but on their page. */
  private toConnections(): NonNullable<Notice['actions']> {
    if (this.navigation.connections()) return [];
    return [{ label: t('Connections'), run: () => this.navigation.openConnections() }];
  }

  /** Tells of the controllers just given their usual cables, met for the first time. */
  private async showCabled() {
    const cabled = await invoke<ControllerCabled[]>('controllers_cabled');
    if (!cabled.length) return;
    const cables = cabled.flatMap((c) => c.cables);
    this.notices.show({
      text: t('{model} cabled', { model: cabled.map((c) => c.model).join(', ') }),
      detail: cabledTo(cables, this.preferences.dj().deckCount),
      actions: [
        ...this.toConnections(),
        { label: t('Undo'), run: () => void this.rig.cut(cables) },
      ],
    });
  }

  /** Another program holds `model`: it plays here once that program lets go. */
  private showWaiting(model: string) {
    this.notices.show({
      text: t('{model} is used by another program', { model }),
      detail: t('Close that program: Prisme takes the controller at once.'),
    });
  }

  /** Looks for the controllers plugged in, and the MIDI outputs the clock can go to. */
  async look() {
    await this.run(async () => {
      const [, outputs] = await Promise.all([
        invoke('look_for_controllers'),
        invoke<string[]>('midi_outputs'),
      ]);
      this.outputs.set(outputs);
    });
  }

  /** Reads the profiles again (the DJ's own changed). */
  reloadProfiles() {
    return this.run(() => invoke('reload_controller_profiles'));
  }

  /** Fetches the profiles published since: how many came. */
  updateProfiles(): Promise<number> {
    return invoke<number>('update_controller_profiles');
  }

  /** Asks where to write what `controller` drives now as a profile, to share or keep, and
   * writes it: where it went, `null` if cancelled. What drives it does not change. */
  async exportProfile(controller: Controller): Promise<string | null> {
    const path = await save({
      defaultPath: controller.exportFile,
      filters: [{ name: 'JSON', extensions: ['json'] }],
    });
    if (!path) return null;
    return invoke<string>('export_controller_profile', { device: controller.name, path });
  }

  openProfilesFolder() {
    return this.run(() => invoke('open_controller_profiles_folder'));
  }

  setEnabled(name: string, enabled: boolean) {
    return this.run(() => invoke('set_controller_enabled', { name, enabled }));
  }

  /** Drives the controller `name` by `file`, another of the profiles offered for it. */
  chooseProfile(name: string, file: string) {
    return this.run(() => invoke('choose_controller_profile', { name, file }));
  }

  /** Sends the MIDI clock, in time with the sync leader, to `name` (`null`: nowhere). */
  setClockOutput(name: string | null) {
    return this.run(() => invoke('set_midi_clock_output', { name }));
  }

  learn(target: string) {
    return this.run(() => invoke('learn_control', { target }));
  }

  cancelLearning() {
    if (this.learning() === null) return;
    return this.run(() => invoke('cancel_learning'));
  }

  /** Reads the steps of `mapping`'s encoder another way. */
  setEncoding(mapping: ControllerMapping, encoding: StepEncoding) {
    const { device, target } = mapping;
    return this.run(() => invoke('set_control_encoding', { device, target, encoding }));
  }

  /** Takes `target` off the controller `device`, its profile's controls included. */
  forget(device: string, target: string) {
    return this.run(() => invoke('forget_control', { device, target }));
  }

  private run(action: () => Promise<unknown>) {
    return attempt(this.engine.error, action);
  }
}

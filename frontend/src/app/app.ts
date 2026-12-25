import { showFocusFromKeysOnly } from './shared/focus-ring';
import { Component, OnInit, computed, inject } from '@angular/core';
import { PreviewService } from './core/services/preview.service';
import { LibraryService } from './core/services/library.service';
import { Titlebar } from './shell/titlebar/titlebar';
import { DeckLines } from './features/decks/deck-line/deck-line';
import { DecksScreen } from './features/decks/decks-screen/decks-screen';
import { Library } from './features/library/library';
import { ExportDialog } from './features/library/export-dialog/export-dialog';
import { ImportDialog } from './features/library/import-dialog/import-dialog';
import { Connections } from './features/connections/connections';
import { SettingsDialog } from './features/settings/settings-dialog';
import { CommandPalette } from './features/command-palette/command-palette';
import { QuickAdd } from './features/quick-add/quick-add';
import { DeckChooser } from './features/library/deck-chooser/deck-chooser';
import { SelectPicker } from './shared/select-picker/select-picker';
import { Confirm } from './shared/confirm/confirm';
import { Tooltip } from './shared/tooltip/tooltip';
import { Phone } from './features/phone/phone';
import { clickWithEveryFinger } from './core/every-finger';
import { dismissSplash } from './core/splash';
import { DECKS_WINDOW, PHONE } from './core/platform';
import { WindowService } from './core/services/window.service';
import { KeyboardService } from './core/keyboard/keyboard.service';
import { ControllerService } from './core/control/controller.service';
import { UpdateService } from './core/services/update.service';
import { EngineService } from './core/services/engine.service';
import { ScreensService } from './core/services/screens.service';
import { SettingsService } from './core/services/settings.service';
import { NavigationService } from './core/services/navigation.service';
import { PreferencesService } from './core/services/preferences.service';
import { RecordingService } from './core/services/recording.service';
import { FileDropService } from './core/services/file-drop.service';
import { SoundCardNoticesService } from './core/services/sound-card-notices.service';
import { NoticeView } from './shared/notice/notice';
import { ToastsView } from './shared/toast/toasts';
import { ModelsDialog } from './features/stems/models-dialog';
import { AssignService } from './core/assign/assign.service';
import { AssignBar } from './shell/assign/assign-bar';
import { AssignLayer } from './shell/assign/assign-layer';

/**
 * Main window layout: title bar, then the decks screen (the waves, each deck's panel) or, while
 * the library is enlarged, a line per deck; the library below; and the dialogs. The decks'
 * own window, on a screen of their own (see `ScreensService`), shows the decks screen alone.
 * On a phone, its own screens.
 */
@Component({
  selector: 'app-root',
  imports: [
    SelectPicker,
    Confirm,
    Tooltip,
    Titlebar,
    DeckLines,
    DecksScreen,
    Library,
    ExportDialog,
    ImportDialog,
    SettingsDialog,
    Connections,
    CommandPalette,
    QuickAdd,
    DeckChooser,
    Phone,
    NoticeView,
    ToastsView,
    ModelsDialog,
    AssignBar,
    AssignLayer,
  ],
  templateUrl: './app.html',
  styleUrl: './app.scss',
})
export class App implements OnInit {
  private readonly engine = inject(EngineService);
  private readonly preview = inject(PreviewService);
  private readonly library = inject(LibraryService);
  private readonly settings = inject(SettingsService);
  private readonly soundCardNotices = inject(SoundCardNoticesService);
  /** The mode giving the buttons their keys, in every window at once. */
  protected readonly assign = inject(AssignService);
  /** Follows the preferences the backend tells from the start. */
  private readonly preferences = inject(PreferencesService);
  private readonly keyboard = inject(KeyboardService);
  /** The backend told what the app mirrors. */
  protected readonly ready = this.engine.ready;
  private readonly controllers = inject(ControllerService);
  private readonly updates = inject(UpdateService);
  protected readonly navigation = inject(NavigationService);
  protected readonly PHONE = PHONE;
  protected readonly DECKS_WINDOW = DECKS_WINDOW;
  private readonly screens = inject(ScreensService);
  /** What the decks' own window shows. */
  protected readonly content = computed(() => this.preferences.ui().decksContent);
  private readonly window = inject(WindowService);
  private readonly recording = inject(RecordingService);
  private readonly fileDrops = inject(FileDropService);
  /** What the main window shows: the decks, or the library enlarged. */
  protected readonly view = this.navigation.view;
  /** The import of another program's collection is offered once, at the first start. */
  private offering = false;

  constructor() {
    // a touch screen, a phone's or a laptop's, takes several fingers at once
    clickWithEveryFinger();
    showFocusFromKeysOnly();
  }

  async ngOnInit() {
    try {
      // what the others read (the preferences among it) comes with the first status
      await this.engine.connect();
      // the decks' own window: their keys, the rest is the main window's
      await Promise.all(
        DECKS_WINDOW
          ? [this.keyboard.start(), this.assign.start()]
          : [
              this.preview.init(),
              this.library.init(),
              this.settings.init(),
              this.soundCardNotices.start(),
              this.keyboard.start(),
              this.assign.start(),
              this.controllers.start(),
              this.screens.init(),
              this.window.init(),
              this.recording.init(),
              this.fileDrops.start(),
            ],
      );
    } catch (err) {
      console.error(err);
    } finally {
      void dismissSplash();
    }
    if (DECKS_WINDOW) return;
    if (this.engine.controls()?.rig.heard === false) this.navigation.openConnections();
    // a computer's backend looks by itself
    if (PHONE) void this.updates.look();
    else {
      this.offering = !this.preferences.library().importOffered;
      this.navigation.importing.set(this.offering);
    }
  }

  protected importClosed() {
    this.navigation.importing.set(false);
    if (!this.offering) return;
    this.offering = false;
    void this.preferences.set('importOffered', true);
  }
}

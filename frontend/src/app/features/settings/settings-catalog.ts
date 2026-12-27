import { ANDROID, PHONE } from '../../core/platform';
import { Text, t } from '../../core/i18n/i18n';
import { SettingsCategory } from '../../core/services/navigation.service';

/** A page of the settings, in the sidebar. */
export interface SettingsPage {
  id: SettingsCategory;
  label: Text;
  description: Text;
  /** More words the search finds the page by. */
  keywords: string;
}

/** A setting: one row of a page, found by the search and the command palette. */
export interface SettingEntry {
  id: string;
  page: SettingsCategory;
  label: Text;
  /** What it does, where its name and its control do not say it. */
  description?: Text;
}

const PAGES: readonly SettingsPage[] = [
  {
    id: 'connections',
    label: () => t('Connections'),
    description: () =>
      t('Where the sound goes: the cables between the sound cards, the decks and the mixer.'),
    keywords:
      'cables ports sound card audio output input driver asio wasapi buffer latency turntables dvs timecode record mixer mixing crossfader curve limiter talkover recording format headphones booth microphone aux',
  },
  {
    id: 'dj',
    label: () => 'DJ',
    description: () => t('Sync, tempo fader, quantize and auto gain.'),
    keywords: 'sync pitch quantize',
  },
  {
    id: 'library',
    label: () => t('Library'),
    description: () => t('Where your music is and how Prisme reads it.'),
    keywords: 'tags bpm key',
  },
  {
    id: 'controllers',
    label: () => t('Controllers'),
    description: () => t('Map the controls of a controller by moving them.'),
    keywords: 'midi hid learn mapping clock',
  },
  {
    id: 'shortcuts',
    label: () => t('Keyboard shortcuts'),
    description: () =>
      t('The key of each action, as printed on yours: press another to change it.'),
    keywords: 'keys keyboard change reassign remap reset',
  },
  {
    id: 'interface',
    label: () => t('Interface'),
    description: () => t('Language, screens and window of Prisme.'),
    keywords: 'language french english waveform colour color rekordbox spectrum',
  },
  {
    id: 'about',
    label: () => t('About'),
    description: () => t('Version, updates and help with a problem.'),
    keywords: 'version update diagnostic',
  },
];

/** The pages a phone has no use for: it has no keyboard. */
const COMPUTER_ONLY: readonly SettingsCategory[] = ['shortcuts'];

export const SETTINGS_PAGES = PHONE ? PAGES.filter((p) => !COMPUTER_ONLY.includes(p.id)) : PAGES;

const ALL_SETTINGS: readonly SettingEntry[] = [
  {
    id: 'dj.sync',
    page: 'dj',
    label: () => t('Sync on a record in relative mode'),
    description: () =>
      t(
        'On a deck a record drives: match once, the pitch fader left free, or stay locked to the leader.',
      ),
  },
  {
    id: 'dj.pitchRange',
    page: 'dj',
    label: () => t('Tempo fader range'),
    description: () => t('For every deck; each can have its own in its menu.'),
  },
  {
    id: 'dj.jogNudge',
    page: 'dj',
    label: () => t('Jog wheel edge'),
    description: () =>
      t('How strongly the edge of a jog wheel pushes or holds back a track that plays.'),
  },
  {
    id: 'dj.quantize',
    page: 'dj',
    label: () => t('Quantize'),
    description: () =>
      t('Cues, loops and jumps land on the beat; stems are cut and brought back on the bar.'),
  },
  {
    id: 'dj.quantizeStep',
    page: 'dj',
    label: () => t('Cue trigger resolution'),
    description: () =>
      t(
        'When a cue pressed while the track plays starts: on the next beat, or sooner, on a fraction of it.',
      ),
  },
  {
    id: 'dj.decks',
    page: 'dj',
    label: () => t('Decks'),
    description: () =>
      t(
        'On an interface for two, C can share the outputs and the turntable of A, and D those of B.',
      ),
  },
  {
    id: 'dj.autoGain',
    page: 'dj',
    label: () => t('Auto gain'),
    description: () => t('Every track plays at the same loudness.'),
  },
  {
    id: 'dj.knobMagnet',
    page: 'dj',
    label: () => t('Magnetic knobs'),
    description: () =>
      t('The knobs with a mark at the top (EQ, filter, balance…) catch at their middle.'),
  },
  {
    id: 'dj.lockControls',
    page: 'dj',
    label: () => t('Controls on the lock screen'),
    description: () =>
      t(
        'Play and pause each deck from the lock screen. Off for a gig, against a press in the pocket.',
      ),
  },
  {
    id: 'dj.screenOn',
    page: 'dj',
    label: () => t('Screen always on'),
    description: () => t('Off, the screen stays on only while a deck plays.'),
  },
  {
    id: 'dj.cueOnLoad',
    page: 'dj',
    label: () => t('Headphones on the deck a track is loaded on'),
    description: () => t('That deck alone in the headphones, to cue it at once.'),
  },
  {
    id: 'dj.protectPlaying',
    page: 'dj',
    label: () => t('Never replace a playing deck'),
    description: () => t('Loading a track there, or ejecting it, is refused without asking.'),
  },
  {
    id: 'library.pauseWhilePlaying',
    page: 'library',
    label: () => t('Pause the analysis of the library while a deck plays'),
    description: () => t('The processor and the disk stay with the sound during a set.'),
  },
  {
    id: 'library.stemsFast',
    page: 'library',
    label: () => t('Separation'),
    description: () =>
      t(
        'Quality: the cleanest stems. Fast: several times faster, for a phone or a computer without a suitable graphics card.',
      ),
  },
  {
    id: 'library.stemsModel',
    page: 'library',
    label: () => t('Vocals separation'),
    description: () => t('About a minute a track with a recent graphics card, far longer without.'),
  },
  {
    id: 'library.stemsFour',
    page: 'library',
    label: () => t('Separation into stems'),
    description: () => t('Vocals, drums, bass and melody from one small model.'),
  },
  {
    id: 'library.stemsDrumsBass',
    page: 'library',
    label: () => t('Drums and bass separation'),
    description: () =>
      t('Splits the instrumental into drums, bass and melody. Needs the vocals separation.'),
  },
  {
    id: 'library.stemsGpu',
    page: 'library',
    label: () => t('Hardware acceleration'),
    description: () =>
      t('The graphics chip separates the tracks, many times faster than the processor.'),
  },
  {
    id: 'library.stemsOnLoad',
    page: 'library',
    label: () => t('Separate the tracks as they are loaded or prepared'),
    description: () =>
      t('On a deck, from where it plays; in Prepare, in the background, ready before the set.'),
  },
  {
    id: 'library.stemsAll',
    page: 'library',
    label: () => t('Separate the whole library'),
    description: () => t("The stems are kept in Prisme's data folder, never beside your music."),
  },
  {
    id: 'interface.language',
    page: 'interface',
    label: () => t('Language'),
  },
  {
    id: 'interface.theme',
    page: 'interface',
    label: () => t('Theme'),
    description: () => t('Contrast: for when the greys are hard to read.'),
  },
  {
    id: 'interface.waveStyle',
    page: 'interface',
    label: () => t('Waveform style'),
  },
  {
    id: 'interface.waveColours',
    page: 'interface',
    label: () => t('Waveform colours'),
  },
  {
    id: 'interface.gridLines',
    page: 'interface',
    label: () => t('Beat grid lines'),
    description: () => t('The lines of the beats and the bars.'),
  },
  {
    id: 'interface.startFullscreen',
    page: 'interface',
    label: () => t('Start in full screen'),
    description: () => t('F11 switches at any time.'),
  },
  {
    id: 'interface.decksScreen',
    page: 'interface',
    label: () => t('Decks on a second screen'),
    description: () => t('The library stays in the main window.'),
  },
  {
    id: 'interface.decksContent',
    page: 'interface',
    label: () => t('Second screen shows'),
  },
  {
    id: 'about.version',
    page: 'about',
    label: () => t('Version'),
    description: () => t('Free software, under the GNU GPL v3.'),
  },
  {
    id: 'about.updates',
    page: 'about',
    label: () => t('Updates'),
    description: () => t('New versions are offered in the title bar.'),
  },
  {
    id: 'about.automaticUpdates',
    page: 'about',
    label: () => t('Automatic updates'),
    description: () => t('New versions download in the background and open at the next start.'),
  },
  {
    id: 'about.diagnostics',
    page: 'about',
    label: () => t('Diagnostic report'),
    description: () =>
      t('Versions, audio setup and the end of the log, to help understand a problem'),
  },
];

/** The settings a phone has no use for: it has one screen. */
const COMPUTER_ONLY_SETTINGS: readonly string[] = [
  'interface.startFullscreen',
  'interface.decksScreen',
  'interface.decksContent',
  'about.automaticUpdates',
];
/** The settings only Android has the means of yet. */
const ANDROID_ONLY_SETTINGS: readonly string[] = ['dj.lockControls'];

export const SETTINGS = ALL_SETTINGS.filter(
  (s) =>
    !(PHONE && COMPUTER_ONLY_SETTINGS.includes(s.id)) &&
    (ANDROID || !ANDROID_ONLY_SETTINGS.includes(s.id)),
);

export const SETTING_BY_ID: ReadonlyMap<string, SettingEntry> = new Map(
  SETTINGS.map((s) => [s.id, s]),
);

/** Lower case without accents, to compare what is typed with what is written. */
export function normalize(text: string): string {
  return text.normalize('NFD').replace(/[̀-ͯ]/g, '').toLowerCase();
}

/** The words typed (normalized) are all in `text`. */
export function matches(words: string[], text: string): boolean {
  const haystack = normalize(text);
  return words.every((w) => haystack.includes(w));
}

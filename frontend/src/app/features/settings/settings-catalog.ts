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
  description: Text;
}

const PAGES: readonly SettingsPage[] = [
  {
    id: 'audio',
    label: () => t('Audio'),
    description: () => t('The sound card and how fast it answers.'),
    keywords: 'asio wasapi core audio alsa jack latency',
  },
  {
    id: 'turntables',
    label: () => t('Turntables'),
    description: () => t('The timecode signal of each record, and how it drives its deck.'),
    keywords:
      'dvs vinyl cd timecode record side serato traktor rekordbox pioneer mixvibes djay scope',
  },
  {
    id: 'mixing',
    label: () => t('Mixing'),
    description: () => t('Your mixer or the one in Prisme, and how it sounds.'),
    keywords: 'crossfader limiter mixer booth microphone mic aux line talkover balance',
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
    description: () => t('Your music files and what Prisme writes into them.'),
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
    keywords: 'language french english',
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
    id: 'audio.driver',
    page: 'audio',
    label: () => t('Driver type'),
    description: () =>
      t(
        'ASIO and JACK answer fastest, then WASAPI exclusive, which silences the other applications on the card; the others work with every device.',
      ),
  },
  {
    id: 'audio.output',
    page: 'audio',
    label: () => t('Output'),
    description: () => t('Where the decks come out.'),
  },
  {
    id: 'audio.buffer',
    page: 'audio',
    label: () => t('Buffer'),
    description: () => t('Smaller is more responsive; raise it if the sound crackles.'),
  },
  {
    id: 'audio.latency',
    page: 'audio',
    label: () => t('Latency'),
    description: () =>
      t(
        'Join an output to an input with a cable and measure: the time from the turntables to the speakers through Prisme, with the devices in use.',
      ),
  },
  {
    id: 'turntables.input',
    page: 'turntables',
    label: () => t('Input (DVS interface)'),
    description: () => t('Deck A reads inputs 1-2, deck B inputs 3-4.'),
  },
  {
    id: 'turntables.simulate',
    page: 'turntables',
    label: () => t('Simulated turntable'),
    description: () =>
      t('A turntable played by Prisme on deck A, to try vinyl control without one.'),
  },
  {
    id: 'turntables.playOn',
    page: 'turntables',
    label: () => t('Play on past the end of the record'),
    description: () =>
      t(
        'The needle past the end of the timecode, the deck plays on by itself until a record takes it back. Off, it follows the record still and stops with it.',
      ),
  },
  {
    id: 'mixing.mode',
    page: 'mixing',
    label: () => t('Mixing'),
    description: () =>
      t(
        'An external mixer takes one output pair per deck: A on 1-2, B on 3-4. The software mixer sends the master on 1-2.',
      ),
  },
  {
    id: 'mixing.allInOne',
    page: 'mixing',
    label: () => t('Mix for an all-in-one controller'),
    description: () =>
      t(
        "With a controller that has no mixer of its own (a DDJ-SB2, an Inpulse), Prisme mixes whatever the mode above: its faders drive Prisme's.",
      ),
  },
  {
    id: 'mixing.headphones',
    page: 'mixing',
    label: () => t('Headphones'),
    description: () =>
      t(
        'Where the software mixer plays the cued decks. Automatic takes outputs 3-4 of a DJ interface, never the surround channels of a computer.',
      ),
  },
  {
    id: 'mixing.booth',
    page: 'mixing',
    label: () => t('Booth'),
    description: () =>
      t('The monitors of the booth: the master on a pair of its own, at its own level.'),
  },
  {
    id: 'mixing.mic',
    page: 'mixing',
    label: () => t('Microphone'),
    description: () =>
      t(
        'On an input the turntables leave free, mixed into the master; its key is beside the crossfader. Heard in the headphones only when cued there.',
      ),
  },
  {
    id: 'mixing.aux',
    page: 'mixing',
    label: () => t('Aux line'),
    description: () =>
      t('A phone, a CD player or a second mixer on a free pair of inputs, mixed into the master.'),
  },
  {
    id: 'mixing.talkover',
    page: 'mixing',
    label: () => t('Talkover'),
    description: () => t('While the microphone is on with TALK, the music ducks by this much.'),
  },
  {
    id: 'mixing.curve',
    page: 'mixing',
    label: () => t('Crossfader curve'),
    description: () => t('Smooth for blending, sharp for scratching.'),
  },
  {
    id: 'mixing.limiter',
    page: 'mixing',
    label: () => t('Master limiter'),
    description: () => t('No clipping on the master, for 1 ms of latency.'),
  },
  {
    id: 'mixing.recordFormat',
    page: 'mixing',
    label: () => t('Recording format'),
    description: () =>
      t('FLAC keeps every detail of the sound in about half the room; WAV opens in every program.'),
  },
  {
    id: 'dj.sync',
    page: 'dj',
    label: () => t('Sync on a record in relative mode'),
    description: () =>
      t(
        'What SYNC does when a record drives the deck. One shot matches once, the pitch fader keeps working; locked follows the leader, the pitch fader ignored.',
      ),
  },
  {
    id: 'dj.pitchRange',
    page: 'dj',
    label: () => t('Tempo fader range'),
    description: () =>
      t(
        'The travel of the tempo faders, as on your turntables: of them all, each deck can then have its own in its menu.',
      ),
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
        'When a cue pressed while the track plays starts: on the next beat, or the next half, quarter or eighth of it. Finer, cues pressed in a row follow each other faster. They are set on the beat whatever this is.',
      ),
  },
  {
    id: 'dj.decks',
    page: 'dj',
    label: () => t('Decks'),
    description: () =>
      t(
        'With four decks on an interface for two, C shares the outputs and the turntable of A, D those of B: the deck put on REL or ABS takes the turntable, the other plays on by itself.',
      ),
  },
  {
    id: 'dj.autoGain',
    page: 'dj',
    label: () => t('Auto gain'),
    description: () =>
      t(
        'Every track plays at the same loudness, measured as it loads: no trim to touch between a quiet one and a loud one.',
      ),
  },
  {
    id: 'dj.knobMagnet',
    page: 'dj',
    label: () => t('Magnetic knobs'),
    description: () =>
      t(
        'The knobs with a mark at the top (EQ, filter, balance…) hold at their middle when turned through it, to find it again without looking.',
      ),
  },
  {
    id: 'dj.lockControls',
    page: 'dj',
    label: () => t('Controls on the lock screen'),
    description: () =>
      t(
        'Play and pause each deck from the player of the lock screen. Off for a gig: nothing a pocket can press.',
      ),
  },
  {
    id: 'dj.screenOn',
    page: 'dj',
    label: () => t('Screen always on'),
    description: () =>
      t(
        'The screen stays on while Prisme is in sight; off, only while a deck plays, and a minute after.',
      ),
  },
  {
    id: 'dj.cueOnLoad',
    page: 'dj',
    label: () => t('Headphones on the deck a track is loaded on'),
    description: () =>
      t('A track loaded on a deck puts that deck alone in the headphones, to cue it at once.'),
  },
  {
    id: 'dj.protectPlaying',
    page: 'dj',
    label: () => t('Never replace a playing deck'),
    description: () =>
      t(
        'A deck that plays keeps its track: a track loaded onto it, or its eject, is refused with a word rather than asked about.',
      ),
  },
  {
    id: 'library.musicFolder',
    page: 'library',
    label: () => t('Music folder'),
    description: () =>
      t(
        'Where Prisme finds and analyses your tracks. Another one is scanned at once; the tracks of the one before leave the library, their cues kept for when they come back.',
      ),
  },
  {
    id: 'library.tags',
    page: 'library',
    label: () => t('Write the tempo and key into the tags of the files'),
    description: () => t('So that Serato, rekordbox and the others find them.'),
  },
  {
    id: 'library.tagsReplace',
    page: 'library',
    label: () => t('Replace those another program wrote'),
    description: () =>
      t(
        'A tempo or a key Mixed In Key or another program put in a file is kept unless this is on.',
      ),
  },
  {
    id: 'library.pauseWhilePlaying',
    page: 'library',
    label: () => t('Pause the analysis of the library while a deck plays'),
    description: () =>
      t(
        'The processor and the disk stay with the sound during a set. A track copied meanwhile is analysed once the decks stop, or as it is loaded.',
      ),
  },
  {
    id: 'library.stemsFast',
    page: 'library',
    label: () => t('Separation'),
    description: () =>
      t(
        'Quality: the large models, the cleanest stems. Fast: one small model for every stem, several times faster, for a phone or a computer without a graphics card worth it.',
      ),
  },
  {
    id: 'library.stemsModel',
    page: 'library',
    label: () => t('Vocals separation'),
    description: () =>
      t(
        'Downloaded once. A track takes a few seconds with a recent graphics card, a few minutes on the processor alone.',
      ),
  },
  {
    id: 'library.stemsFour',
    page: 'library',
    label: () => t('Separation into stems'),
    description: () =>
      t(
        'Vocals, drums, bass and melody from one small model, downloaded once, to mute each on its own.',
      ),
  },
  {
    id: 'library.stemsDrumsBass',
    page: 'library',
    label: () => t('Drums and bass separation'),
    description: () =>
      t(
        'Splits the instrumental into drums, bass and melody, to mute each on its own. Needs the vocals separation, and takes two to three times as long.',
      ),
  },
  {
    id: 'library.stemsGpu',
    page: 'library',
    label: () => t('Hardware acceleration'),
    description: () =>
      t(
        'The graphics chip separates the tracks, many times faster than the processor alone. Off, a track takes minutes: none is separated as it loads unless asked.',
      ),
  },
  {
    id: 'library.stemsOnLoad',
    page: 'library',
    label: () => t('Separate the tracks as they are loaded or prepared'),
    description: () =>
      t(
        'A track loaded on a deck right away, from where it plays: its stems come within seconds. A track put in Prepare in the background, ready before the set. Off at first on a phone and on a computer without a graphics card for it: the processor alone takes minutes a track.',
      ),
  },
  {
    id: 'library.stemsAll',
    page: 'library',
    label: () => t('Separate the whole library'),
    description: () =>
      t(
        'The stems are stored next to each track, in a .prisme folder: copy your music to another computer and its separations come along.',
      ),
  },
  {
    id: 'interface.language',
    page: 'interface',
    label: () => t('Language'),
    description: () => t('The whole interface changes at once.'),
  },
  {
    id: 'interface.theme',
    page: 'interface',
    label: () => t('Theme'),
    description: () =>
      t(
        'Dark for a booth, light for daylight, contrast when the greys are hard to read; or as the system is.',
      ),
  },
  {
    id: 'interface.decksScreen',
    page: 'interface',
    label: () => t('Decks on a screen of their own'),
    description: () =>
      t(
        "In a window of their own, full screen on the screen chosen: a laptop's second screen, a touch screen. The main window goes where you like.",
      ),
  },
  {
    id: 'interface.decksLayout',
    page: 'interface',
    label: () => t('Decks window layout'),
    description: () =>
      t(
        'As a controller, the waveforms across the screen and the pads and mixer under them; or a lane per deck, as in the main window. Automatic takes the lanes on a screen far wider than high.',
      ),
  },
  {
    id: 'interface.startFullscreen',
    page: 'interface',
    label: () => t('Start in full screen'),
    description: () =>
      t(
        "Without the system's bars. Else Prisme opens filling its screen. F11 switches at any time.",
      ),
  },
  {
    id: 'about.version',
    page: 'about',
    label: () => t('Version'),
    description: () => t('Prisme is free software, under the GNU GPL v3.'),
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
    description: () =>
      t(
        'New versions download in the background and open at the next start, without an installer.',
      ),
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
  'interface.decksScreen',
  'interface.decksLayout',
  'interface.startFullscreen',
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

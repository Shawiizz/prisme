import { WritableSignal } from '@angular/core';
import { deckLetter } from '../shared/time';
import { t } from './i18n/i18n';
import { BACKEND_NAMES } from './models/audio';
import type { BackendError, CardAsked } from './models/backend';

type Code = BackendError['code'];
/** The error of code `C`. */
type Of<C extends Code> = Extract<BackendError, { code: C }>;

const onDeck = (deck: number) => ({ deck: deckLetter(deck) });
const told = (e: { message: string }) => e.message;

/** The words of each error. */
const TEXTS: { [C in Code]: (e: Of<C>) => string } = {
  audioNotRunning: () => t('The audio is not running'),
  noStemsModel: () => t('The separation model is not installed'),
  invalidDeck: (e) => t('There is no deck {deck}', onDeck(e.deck)),
  noTrack: (e) => t('No track on deck {deck}', onDeck(e.deck)),
  emptyCrateName: () => t('A crate needs a name'),
  emptyFxChainName: () => t('A chain of effects needs a name'),
  noSavedFxChain: () => t('This chain of effects is no longer saved'),
  smartCrate: () => t('A smart crate picks its own tracks'),
  noListPinned: () => t('No list is pinned'),
  emptySet: () => t('Add a track to the list first'),
  noRule: () => t('A smart crate needs a rule'),
  ruleYear: (e) => t('Rule {n}: a year is a whole number', { n: e.rule + 1 }),
  ruleKey: (e) =>
    t('Rule {n}: {key} is not a key of the Camelot wheel', { n: e.rule + 1, key: e.key }),
  noBeatGrid: (e) => t('Deck {deck} has no beat grid', onDeck(e.deck)),
  invalidBpm: (e) => t('{bpm} BPM is out of range', e),
  pinRefused: (e) => t('Deck {deck}: no beat can be pinned there', onDeck(e.deck)),
  invalidKey: (e) => t('Unknown key {key}', e),
  sampleTooLong: (e) =>
    t('A sampler sound lasts {seconds} s at most: load longer files on a deck', e),
  alreadyRecording: () => t('Already recording'),
  silentMaster: () =>
    t('Your own mixer mixes: the master of Prisme plays nothing. Record the inputs of your mixer'),
  noPreviewOutput: () =>
    t('No headphones of their own to preview in: choose their outputs in the settings'),
  noRecordSource: () =>
    t('Nothing to record without asking: choose the inputs of your mixer in the Rec menu'),
  inputTaken: (e) =>
    e.live === 'mic'
      ? t('The microphone has one of these inputs')
      : t('The aux line has one of these inputs'),
  deckPlays: (e) =>
    e.eject
      ? t('Deck {deck} is playing: its track stays on it', onDeck(e.deck))
      : t('Deck {deck} is playing: nothing is loaded on it', onDeck(e.deck)),
  confirmReplace: (e) => t('Deck {deck} is playing', onDeck(e.deck)),
  confirmTurntables: () => t('Turn the turntables on?'),
  recordHolds: (e) => t('The record holds deck {deck} in ABS', onDeck(e.deck)),
  noTurntableInput: (e) =>
    t('The {driver} driver has no input for the turntables', {
      driver: BACKEND_NAMES[e.driver],
    }),
  folderNotFound: () => t('This folder cannot be found'),
  folderAlreadyIn: (e) => t('Already among your folders, in {folder}', e),
  folderHoldsAnother: (e) => t('It holds {folder}, already one of your folders', e),
  foldersFixed: () => t('The folders of the library cannot be changed on this device'),
  mainFolderStays: () => t('The main folder stays: change it in the settings'),
  genreNotWritten: (e) =>
    e.files.length === 1
      ? t('Genre not written into {file}', { file: e.files[0] })
      : t('Genre not written into {count} files', { count: e.files.length }),
  controllerUnplugged: (e) => t('Controller {controller} is not plugged in', e),
  unknownFormat: (e) => t('Unknown timecode {format}', e),
  engineBusy: () => t('The engine is busy, try again'),
  inputsNotAllowed: () =>
    t('Allow Prisme to listen to the inputs of the sound card, then apply again'),
  notTheUpdate: () => t('The file downloaded is not the new version of Prisme'),
  decksPlay: () => t('A deck is playing: the new version installs once they are all stopped'),
  noOutputDevice: () => t('No audio output found'),
  deviceNotFound: (e) =>
    e.device
      ? t('Audio device not found: {device}', e)
      : t('No sound card found: plug it in, and let Prisme use it if asked'),
  backendUnavailable: (e) =>
    t('{backend} is not available on this computer', { backend: BACKEND_NAMES[e.backend] }),
  sampleRateMismatch: (e) =>
    t(
      'The input runs at {input} Hz but the output at {output} Hz: set both devices to the same rate',
      e,
    ),
  usbAsked: (e) => cardAskedText({ card: e.card, refused: false }),
  usbRefused: (e) => cardAskedText({ card: e.card, refused: true }),
  deviceHeld: (e) => t('{device} is held by another application', e),
  exclusiveRefused: (e) =>
    t(
      'Windows does not let applications hold {device} alone: allow it in the device’s properties, Advanced tab',
      e,
    ),
  noClick: (e) =>
    t('No click came back from output {output} to input {input}: is the cable there?', e),
  cannotOpen: (e) => t('Cannot open {path}', e),
  unreadableFile: () => t('Unsupported or damaged file'),
  library: told,
  rekordbox: told,
  midi: (e) => `MIDI: ${e.message}`,
  hid: (e) => `HID: ${e.message}`,
  media: told,
  audio: told,
  io: told,
  notPerformed: told,
  other: told,
};

/** A USB card the DJ is asked to let Prisme open, or refused it, in words. */
export function cardAskedText({ card, refused }: CardAsked): string {
  return refused
    ? t('The card {card} was not allowed: choose it again in the settings', { card })
    : t('Allow Prisme to use the card {card}', { card });
}

/** What failed, to show: a failure of the backend in the UI's language, anything else as it
 * says it. Worded as it happens: an error shown keeps its words if the language changes. */
export function errorText(error: unknown): string {
  if (!isBackendError(error)) return String(error);
  return (TEXTS[error.code] as (e: BackendError) => string)(error);
}

/** Does `work`, a call to the backend: `error` says why it failed, until one succeeds. Whether
 * it succeeded. */
export async function attempt(
  error: WritableSignal<string | null>,
  work: () => Promise<unknown>,
): Promise<boolean> {
  try {
    await work();
    error.set(null);
    return true;
  } catch (e) {
    error.set(errorText(e));
    return false;
  }
}

export function isBackendError(error: unknown): error is BackendError {
  return typeof error === 'object' && error !== null && 'code' in error;
}

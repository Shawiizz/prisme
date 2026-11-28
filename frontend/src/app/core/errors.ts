import { WritableSignal } from '@angular/core';
import { deckLetter } from '../shared/time';
import { Params, t } from './i18n/i18n';
import type { BackendError, CardAsked } from './models/backend';

const onDeck = (p: Params) => ({ ...p, deck: deckLetter(Number(p['deck'])) });

/** The words of each code. */
const TEXTS: Record<string, (p: Params) => string> = {
  audioNotRunning: () => t('The audio is not running'),
  noStemsModel: () => t('The separation model is not installed'),
  invalidDeck: (p) => t('There is no deck {deck}', onDeck(p)),
  noTrack: (p) => t('No track on deck {deck}', onDeck(p)),
  emptyCrateName: () => t('A crate needs a name'),
  smartCrate: () => t('A smart crate picks its own tracks'),
  noListPinned: () => t('No list is pinned'),
  emptySet: () => t('Add a track to the list first'),
  noRule: () => t('A smart crate needs a rule'),
  ruleYear: (p) => t('Rule {n}: a year is a whole number', { n: Number(p['rule']) + 1 }),
  ruleKey: (p) =>
    t('Rule {n}: {key} is not a key of the Camelot wheel', {
      n: Number(p['rule']) + 1,
      key: String(p['key']),
    }),
  noBeatGrid: (p) => t('Deck {deck} has no beat grid', onDeck(p)),
  invalidBpm: (p) => t('{bpm} BPM is out of range', p),
  pinRefused: (p) => t('Deck {deck}: no beat can be pinned there', onDeck(p)),
  invalidKey: (p) => t('Unknown key {key}', p),
  sampleTooLong: (p) =>
    t('A sampler sound lasts {seconds} s at most: load longer files on a deck', p),
  controllerUnplugged: (p) => t('Controller {controller} is not plugged in', p),
  unknownFormat: (p) => t('Unknown timecode {format}', p),
  engineBusy: () => t('The engine is busy, try again'),
  noTurntableInput: (p) => t('The {driver} driver has no input for the turntables', p),
  inputsNotAllowed: () =>
    t('Allow Prisme to listen to the inputs of the sound card, then apply again'),
  notTheUpdate: () => t('The file downloaded is not the new version of Prisme'),
  alreadyRecording: () => t('Already recording'),
  silentMaster: () =>
    t('Your own mixer mixes: the master of Prisme plays nothing. Record the inputs of your mixer'),
  noPreviewOutput: () =>
    t('No headphones of their own to preview in: choose their outputs in the settings'),
  inputTaken: (p) =>
    p['source'] === 'mic'
      ? t('The microphone has one of these inputs')
      : t('The aux line has one of these inputs'),
  noRecordSource: () =>
    t('Nothing to record without asking: choose the inputs of your mixer in the Rec menu'),
  genreNotWritten: (p) =>
    p['count'] === 1
      ? t('Genre not written into {file}', p)
      : t('Genre not written into {count} files', p),
  noOutputDevice: () => t('No audio output found'),
  deviceNotFound: (p) =>
    p['device']
      ? t('Audio device not found: {device}', p)
      : t('No sound card found: plug it in, and let Prisme use it if asked'),
  usbAsked: (p) => cardAskedText({ card: String(p['card']), refused: false }),
  usbRefused: (p) => cardAskedText({ card: String(p['card']), refused: true }),
  backendUnavailable: (p) => t('{backend} is not available on this computer', p),
  sampleRateMismatch: (p) =>
    t(
      'The input runs at {input} Hz but the output at {output} Hz: set both devices to the same rate',
      p,
    ),
  noClick: (p) =>
    t('No click came back from output {output} to input {input}: is the cable there?', p),
  cannotOpen: (p) => t('Cannot open {path}', p),
  unreadableFile: () => t('Unsupported or damaged file'),
  folderNotFound: () => t('This folder cannot be found'),
  folderAlreadyIn: (p) => t('Already among your folders, in {folder}', p),
  folderHoldsAnother: (p) => t('It holds {folder}, already one of your folders', p),
  foldersFixed: () => t('The folders of the library cannot be changed on this device'),
  mainFolderStays: () => t('The main folder stays: change it in the settings'),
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
  return TEXTS[error.code]?.(error.params) ?? error.message;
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
  return typeof error === 'object' && error !== null && 'code' in error && 'message' in error;
}

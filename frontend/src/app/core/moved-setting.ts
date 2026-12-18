import { EFFECT_NAMES } from './effects';
import type { Band, StemPart } from './models/backend';

/** What a knob of an effect slot sets: its level, its main and second knobs, its period, the
 * effect it plays, or whether it plays. */
export type FxSetting = 'mix' | 'amount' | 'param2' | 'beats' | 'kind' | 'on';

/** What the mixer sets beside the channels; `samplers`, the level of every deck's sampler. */
export type MixerSetting =
  | 'crossfader'
  | 'cueMix'
  | 'headphones'
  | 'main'
  | 'balance'
  | 'booth'
  | 'mic'
  | 'aux'
  | 'samplers';

/** What a deck sets beside its EQ, its stems and its effect slots. */
export type DeckSetting =
  | 'trim'
  | 'filter'
  | 'volume'
  | 'tempo'
  | 'key'
  | 'keyLock'
  | 'cue'
  | 'mute'
  | 'samplerGain'
  | 'fxChain';

/** A setting an action moves: of a deck, or of the mixer (`deck` null). The effects' `slot`
 * is null for the knob that turns them all. */
export type Setting =
  | { deck: number; of: 'eq'; band: Band }
  | { deck: number; of: 'stem'; part: StemPart }
  | { deck: number; of: 'fx'; slot: number | null; knob: FxSetting }
  | { deck: number; of: DeckSetting }
  | { deck: null; of: MixerSetting };

const MIXER: Record<string, MixerSetting> = {
  'mixer.crossfader': 'crossfader',
  'mixer.cueMix': 'cueMix',
  'mixer.headphones': 'headphones',
  'mixer.main': 'main',
  'mixer.balance': 'balance',
  'mixer.booth': 'booth',
  'mixer.mic': 'mic',
  'mixer.mic.on': 'mic',
  'mixer.aux': 'aux',
  'mixer.aux.on': 'aux',
  'sampler.gain': 'samplers',
};
/** A deck's settings by the action, its switches turned over or on or off alike. */
const DECK: Record<string, DeckSetting> = {
  pitch: 'tempo',
  tempo: 'tempo',
  'tempo.up': 'tempo',
  'tempo.down': 'tempo',
  'tempo.reset': 'tempo',
  trim: 'trim',
  filter: 'filter',
  'filter.toggle': 'filter',
  volume: 'volume',
  key: 'key',
  'key.up': 'key',
  'key.down': 'key',
  'key.reset': 'key',
  'key.sync': 'key',
  keylock: 'keyLock',
  headphones: 'cue',
  'headphones.solo': 'cue',
  mute: 'mute',
  'sampler.gain': 'samplerGain',
  'fx.chain': 'fxChain',
};
const PARTS: readonly string[] = ['vocals', 'instrumental', 'drums', 'bass', 'melody'];
const EFFECTS = Object.keys(EFFECT_NAMES);

/** What an action of an effect slot sets: none for its focus. */
function fxSetting(action: string | undefined): FxSetting | null {
  if (action === undefined || ['on', 'off', 'held'].includes(action)) return 'on';
  if (action === 'mix' || action === 'amount' || action === 'param2') return action;
  if (action === 'period' || action === 'beats') return 'beats';
  if (['kind', 'next', 'previous', ...EFFECTS].includes(action)) return 'kind';
  return null;
}

/** The setting the action `id` moves, as a controller or a key moves it: none for what plays
 * the track, browses or lays the screen out. */
export function settingOf(id: string): Setting | null {
  const mixer = MIXER[id];
  if (mixer) return { deck: null, of: mixer };
  const named = /^deck([1-4])\.(.+)$/.exec(id);
  if (!named) return null;
  const deck = Number(named[1]) - 1;
  const action = named[2].replace(/\.(on|off)$/, '');
  const of = DECK[action];
  if (of) return { deck, of };
  if (/^key\.[+-]?\d+$/.test(action)) return { deck, of: 'key' };
  if (action === 'fx.super') return { deck, of: 'fx', slot: null, knob: 'amount' };
  const band = /^eq\.(low|mid|high)(\.kill(\.toggle)?)?$/.exec(action);
  if (band) return { deck, of: 'eq', band: band[1] as Band };
  const part = /^(\w+)(\.level)?$/.exec(action);
  if (part && PARTS.includes(part[1])) return { deck, of: 'stem', part: part[1] as StemPart };
  const fx = /^fx([23])?(?:\.(\w+))?$/.exec(named[2]);
  const knob = fx && fxSetting(fx[2]);
  if (!fx || !knob) return null;
  return { deck, of: 'fx', slot: fx[1] ? Number(fx[1]) - 1 : 0, knob };
}

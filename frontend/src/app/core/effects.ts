import { Text, t } from './i18n/i18n';
import type { EffectKind } from './models/backend';

/** The name of each beat effect, in full. */
export const EFFECT_NAMES: Record<EffectKind, Text> = {
  echo: () => t('Echo'),
  pingPong: () => t('Ping-pong echo'),
  reverb: () => t('Reverb'),
  flanger: () => t('Flanger'),
  phaser: () => t('Phaser'),
  filter: () => t('Filter'),
  gate: () => t('Gate'),
  bitcrusher: () => t('Bitcrusher'),
};

/** How an effects' pad shows its effect: its name in four letters on a narrow pad, with what
 * its AMOUNT knob does. */
export const EFFECT_PADS: Record<EffectKind, { label: string; short: string; title: Text }> = {
  echo: { label: 'ECHO', short: 'ECHO', title: () => t('Echo on the beat · amount: feedback') },
  pingPong: {
    label: 'PING',
    short: 'PING',
    title: () => t('Ping-pong echo, bouncing left and right · amount: feedback'),
  },
  reverb: { label: 'VERB', short: 'VERB', title: () => t('Reverb · amount: room size') },
  flanger: { label: 'FLANGE', short: 'FLNG', title: () => t('Flanger · amount: feedback') },
  phaser: { label: 'PHASE', short: 'PHSR', title: () => t('Phaser · amount: feedback') },
  filter: {
    label: 'FILTER',
    short: 'FLTR',
    title: () => t('Filter sweeping on the beat · amount: depth'),
  },
  gate: {
    label: 'GATE',
    short: 'GATE',
    title: () => t('Gate, cutting the sound on the beat · amount: depth'),
  },
  bitcrusher: {
    label: 'CRUSH',
    short: 'CRSH',
    title: () => t('Bitcrusher, lowering the resolution · amount: crush'),
  },
};

/** What the second knob of each effect does: its label on the knob, and its name in full. */
export const PARAM2: Record<EffectKind, { label: string; name: Text }> = {
  echo: { label: 'TONE', name: () => t('Tone of the repeats') },
  pingPong: { label: 'TONE', name: () => t('Tone of the repeats') },
  reverb: { label: 'DAMP', name: () => t('Damping of the room') },
  flanger: { label: 'WIDTH', name: () => t('Width of the sweep') },
  phaser: { label: 'DEPTH', name: () => t('Depth of the sweep') },
  filter: { label: 'RESO', name: () => t('Resonance') },
  gate: { label: 'LENGTH', name: () => t('How long the gate stays open') },
  bitcrusher: { label: 'HOLD', name: () => t('Downsampling') },
};

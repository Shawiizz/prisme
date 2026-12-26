import { Injectable, computed, inject } from '@angular/core';
import { EngineService } from './engine.service';
import type {
  Band,
  ChannelStrip,
  CrossfaderCurve,
  EqCut,
  LiveSource,
  LiveState,
  MixerKnobs,
  RoutingState,
  StemPart,
  StripKnobs,
} from '../models/backend';

/**
 * The software mixer (channel strips, faders, crossfader, the microphone and the aux line,
 * master limiter and balance) and its headphones, as the backend tells them. Where it is heard
 * is the connections' (see `RigService`).
 */
@Injectable({ providedIn: 'root' })
export class MixerService {
  private readonly engine = inject(EngineService);

  /** The mixer as the backend last told it: the same while it tells other sections. */
  private readonly told = computed(() => this.engine.told().mixer);
  /** What the backend last told of the decks the mixer takes and of its live inputs. */
  private readonly routed = computed<RoutingState>(() => this.engine.told().routing);

  /** The knobs beside the channels, and the crossfader, as the backend shows them. */
  readonly knobs = computed<MixerKnobs>(() => this.told().knobs);
  /** Headphones: the cue on the left and the master on the right, each in mono. */
  readonly splitCue = computed(() => this.told().splitCue);
  /** What the EQ knobs do full left. */
  readonly eqCut = computed<EqCut>(() => this.told().eqCut);
  readonly crossfaderCurve = computed<CrossfaderCurve>(() => this.told().crossfaderCurve);
  /** The crossfader's sides swapped: towards the left, the decks on the right come in. */
  readonly crossfaderReverse = computed(() => this.told().crossfaderReverse);
  readonly limiter = computed(() => this.told().limiter);
  /** The mixer's own effects, which the effect section of a controller plays. */
  readonly unit = computed(() => this.told().unit);
  /** They are played on something: a controller has them, the screen shows them. */
  readonly unitPlays = computed(() => this.unit().master || this.unit().decks.some((on) => on));
  /** The microphone and the aux line: a cable comes into them (`wired`), they are on, they are
   * heard in the headphones. */
  readonly mic = computed<LiveState>(() => this.routed().mic);
  readonly aux = computed<LiveState>(() => this.routed().aux);
  /** While the microphone is on, the music ducks by `talkoverDepthDb`. */
  readonly talkover = computed(() => this.told().talkover);
  readonly talkoverDepthDb = computed(() => this.told().talkoverDepthDb);
  /** The software mixer is in use for some deck. */
  readonly internal = computed(() => this.routed().internal);
  /** The trims, the EQ and the mixer's effects act on the decks: it is, or a controller drives it
   * beside an external mixer, which keeps the faders. */
  readonly channels = computed(() => this.routed().channels);
  /** Something is cabled to the recording. */
  readonly recordCabled = computed(() => this.routed().recordCabled);
  /** What the Rec menu offers. */
  readonly recordOptions = computed<RoutingState['recordOptions']>(
    () => this.routed().recordOptions,
  );

  live(source: LiveSource) {
    return source === 'mic' ? this.mic : this.aux;
  }

  setEqCut(cut: EqCut) {
    return this.engine.call('set_eq_cut', { cut });
  }

  setTalkoverDepth(db: number) {
    return this.engine.call('set_talkover_depth', { db });
  }

  setVolume(deck: number, gain: number) {
    return this.engine.move(`deck${deck + 1}.volume`, gain);
  }

  setDeckCue(deck: number, enabled: boolean) {
    return this.engine.turn(`deck${deck + 1}.headphones`, enabled);
  }

  /** The headphones on `deck` alone. */
  soloCue(deck: number) {
    return this.engine.perform(`deck${deck + 1}.headphones.solo`, 1);
  }

  /** The crossfader, where it stands (0 left to 1). */
  setCrossfader(position: number) {
    return this.engine.move('mixer.crossfader', position);
  }

  setCueMix(mix: number) {
    return this.engine.move('mixer.cueMix', mix);
  }

  /** The headphones' level, where its knob stands (0 to 1). */
  setHeadphoneLevel(knob: number) {
    return this.engine.move('mixer.headphones', knob);
  }

  strip(deck: number): ChannelStrip {
    return this.engine.decks()[deck].strip;
  }

  /** The knobs of `deck`'s channel. */
  stripKnobs(deck: number): StripKnobs {
    return this.engine.decks()[deck].knobs;
  }

  /** The gain of `deck`, where its knob stands (0 to 1). */
  setTrim(deck: number, knob: number) {
    return this.engine.move(`deck${deck + 1}.trim`, knob);
  }

  /** `band` of `deck`, where its knob stands (0 to 1). */
  setEq(deck: number, band: Band, knob: number) {
    return this.engine.move(`deck${deck + 1}.eq.${band}`, knob);
  }

  /** `band` of `deck` killed, or back. */
  toggleKill(deck: number, band: Band) {
    return this.engine.perform(`deck${deck + 1}.eq.${band}.kill.toggle`, 1);
  }

  /** How loud a part of the track on `deck` plays (0 to 1, until the next load). */
  setStemLevel(deck: number, part: StemPart, level: number) {
    return this.engine.move(`deck${deck + 1}.${part}.level`, level);
  }

  /** Mutes or plays a part of the track on `deck`, on the next bar with quantize. */
  toggleStem(deck: number, part: StemPart) {
    return this.engine.press(deck, part);
  }

  /** The filter of `deck`, where its knob stands (0 to 1). */
  setFilter(deck: number, knob: number) {
    return this.engine.move(`deck${deck + 1}.filter`, knob);
  }

  setCrossfaderCurve(curve: CrossfaderCurve) {
    return this.engine.perform(`mixer.crossfaderCurve.${curve}`, 1);
  }

  setLimiter(enabled: boolean) {
    return this.engine.call('set_limiter', { enabled });
  }
}

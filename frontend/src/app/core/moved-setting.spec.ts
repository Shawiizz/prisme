import { settingOf } from './moved-setting';

describe('settingOf', () => {
  it('reads the setting a deck’s knob, fader, switch or key moves', () => {
    const read = (id: string) => {
      const setting = settingOf(id);
      return setting && `${setting.deck}:${Object.values(setting).slice(1).join(':')}`;
    };
    const settings = {
      'deck1.eq.low': '0:eq:low',
      'deck2.eq.high.kill': '1:eq:high',
      'deck1.eq.mid.kill.toggle': '0:eq:mid',
      'deck1.trim': '0:trim',
      'deck1.filter.toggle': '0:filter',
      'deck4.volume': '3:volume',
      'deck1.pitch': '0:tempo',
      'deck1.tempo.down': '0:tempo',
      'deck1.key.+2': '0:key',
      'deck1.key.up': '0:key',
      'deck1.keylock.on': '0:keyLock',
      'deck1.headphones': '0:cue',
      'deck1.headphones.solo': '0:cue',
      'deck2.mute.off': '1:mute',
      'deck1.vocals': '0:stem:vocals',
      'deck1.drums.level': '0:stem:drums',
      'deck1.sampler.gain': '0:samplerGain',
      'deck1.fx.chain': '0:fxChain',
      'deck1.fx': '0:fx:0:on',
      'deck1.fx2.held': '0:fx:1:on',
      'deck1.fx3.mix': '0:fx:2:mix',
      'deck1.fx.param2': '0:fx:0:param2',
      'deck1.fx2.period': '0:fx:1:beats',
      'deck1.fx.pingPong': '0:fx:0:kind',
      'deck1.fx.next': '0:fx:0:kind',
      'deck1.fx.super': '0:fx::amount',
      'mixer.crossfader': 'null:crossfader',
      'mixer.cueMix': 'null:cueMix',
      'mixer.mic.on': 'null:mic',
      'sampler.gain': 'null:samplers',
    };
    expect(Object.fromEntries(Object.keys(settings).map((id) => [id, read(id)]))).toEqual(settings);
  });

  it('reads none in what plays, browses or lays the screen out', () => {
    const others = [
      'deck1.play',
      'deck1.jog',
      'deck1.position',
      'deck1.hotcue3',
      'deck1.loop.4',
      'deck1.sync',
      'deck1.fx.focus',
      'deck1.fx.knob1',
      'deck1.sample2',
      'library.browse',
      'general.library',
      'mixer.talkover',
      'mode.deck.b',
    ];
    expect(others.map(settingOf)).toEqual(others.map(() => null));
  });
});

//! The unit of effects of the software mixer: played on the master's music or on the decks
//! chosen together, after their faders; on each deck's own outputs, alone, with an external mixer.

mod common;

use common::{constant_track, sine_track, Rig, BLOCK, SR};
use prisme_engine::{Band, Chain, ChannelSet, Command, EffectKind, OutputRouting, UnitTo};

/// Deck A at a steady 0.5, deck B at 0.25, both playing.
fn two_decks() -> Rig {
    let mut rig = Rig::new();
    for (deck, level) in [(0, 0.5), (1, 0.25)] {
        rig.send(Command::LoadTrack { deck, track: constant_track(10.0, level) });
        rig.send(Command::SetPlaying { deck, playing: true });
    }
    rig
}

/// An effect in the unit's first slot, at full level.
fn put(rig: &mut Rig, kind: EffectKind, amount: f32) {
    let chain = Chain::Unit;
    rig.send(Command::SetFx { chain, slot: 0, kind });
    rig.send(Command::SetFxAmount { chain, slot: 0, amount });
    rig.send(Command::SetFxMix { chain, slot: 0, mix: 1.0 });
    rig.send(Command::SetFxEnabled { chain, slot: 0, enabled: true });
}

fn to_decks(decks: [bool; 4]) -> Command {
    Command::SetUnitTo { to: UnitTo { master: false, decks } }
}

/// The left output for about `seconds`.
fn record(rig: &mut Rig, seconds: f64) -> Vec<f32> {
    let blocks = (seconds * SR as f64 / BLOCK as f64) as usize;
    (0..blocks)
        .flat_map(|_| {
            rig.run(BLOCK as f64 / SR as f64);
            rig.output().iter().step_by(2).copied().collect::<Vec<_>>()
        })
        .collect()
}

fn share(signal: &[f32], below: f32) -> f32 {
    signal.iter().filter(|v| v.abs() < below).count() as f32 / signal.len() as f32
}

#[test]
fn the_unit_with_nothing_on_or_on_nothing_changes_nothing() {
    let dry = {
        let mut rig = two_decks();
        rig.run(0.2);
        record(&mut rig, 1.0)
    };
    let mut rig = two_decks();
    rig.send(Command::SetUnitTo { to: UnitTo { master: true, decks: [false; 4] } });
    rig.run(0.1);
    rig.send(to_decks([false, true, false, false]));
    rig.run(0.1);
    let through = record(&mut rig, 1.0);
    let off = |(a, b): (&f32, &f32)| (a - b).abs() > 1e-6;
    assert!(!through.iter().zip(&dry).any(off), "through the unit, no effect on");

    put(&mut rig, EffectKind::Gate, 1.0);
    rig.send(to_decks([false; 4]));
    rig.run(0.2);
    let dry = record(&mut rig, 1.0);
    assert!(dry.iter().all(|v| (v - 0.75).abs() < 1e-5), "an effect on nothing");
}

#[test]
fn the_unit_plays_on_the_decks_chosen_alone() {
    let mut rig = two_decks();
    put(&mut rig, EffectKind::Gate, 1.0);
    rig.send(to_decks([false, true, false, false]));
    rig.run(0.5);
    let gated_b = record(&mut rig, 2.0);
    // deck A at 0.5 and B at 0.25
    assert_eq!(share(&gated_b, 0.499), 0.0, "deck A whole");
    let b_gated = share(&gated_b, 0.625);
    assert!((0.4..0.6).contains(&b_gated), "deck B gated half of each beat: {b_gated}");

    rig.send(Command::SetUnitTo { to: UnitTo { master: true, decks: [false; 4] } });
    rig.run(0.5);
    let silent = share(&record(&mut rig, 2.0), 0.01);
    assert!((0.4..0.6).contains(&silent), "the whole master gated: {silent}");
}

/// Two decks on the pairs of their own of an external mixer, whose channels act or not.
fn mixed_outside(channel: bool) -> Rig {
    let mut rig = Rig::with_outputs(4);
    let mut routing = OutputRouting::external([Some(0), Some(2), None, None], ChannelSet::NONE);
    for deck in &mut routing.decks {
        deck.channel = channel;
    }
    rig.send(Command::SetRouting { routing });
    for (deck, level) in [(0, 0.5), (1, 0.25)] {
        rig.send(Command::LoadTrack { deck, track: constant_track(20.0, level) });
        rig.send(Command::SetPlaying { deck, playing: true });
    }
    rig
}

/// The left side of each deck's pair for about `seconds`.
fn record_pairs(rig: &mut Rig, seconds: f64) -> [Vec<f32>; 2] {
    let mut pairs = [Vec::new(), Vec::new()];
    for _ in 0..(seconds * SR as f64 / BLOCK as f64) as usize {
        rig.run(BLOCK as f64 / SR as f64);
        for (pair, heard) in pairs.iter_mut().enumerate() {
            heard.extend(rig.output().iter().skip(pair * 2).step_by(4));
        }
    }
    pairs
}

#[test]
fn with_an_external_mixer_the_unit_plays_on_each_deck_s_own_outputs() {
    let mut rig = mixed_outside(true);
    put(&mut rig, EffectKind::Gate, 1.0);
    rig.send(to_decks([false, true, false, false]));
    rig.run(0.5);
    let [a, b] = record_pairs(&mut rig, 2.0);
    assert!(a.iter().all(|v| (v - 0.5).abs() < 1e-5), "deck A whole");
    assert!((0.4..0.6).contains(&share(&b, 0.01)), "deck B gated: {}", share(&b, 0.01));

    rig.send(Command::SetUnitTo { to: UnitTo { master: true, decks: [false; 4] } });
    rig.run(0.5);
    for (deck, heard) in record_pairs(&mut rig, 2.0).iter().enumerate() {
        assert!((0.4..0.6).contains(&share(heard, 0.01)), "deck {deck}, on the whole music");
    }
}

#[test]
fn with_an_external_mixer_the_trim_and_the_eq_act_and_the_faders_do_not() {
    for channel in [true, false] {
        let mut rig = mixed_outside(channel);
        put(&mut rig, EffectKind::Gate, 1.0);
        rig.send(Command::SetVolume { deck: 0, gain: 0.0 });
        rig.send(Command::SetCrossfader { position: 1.0 });
        rig.run(0.2);
        assert!((rig.output_frame()[0] - 0.5).abs() < 1e-5, "{channel}: the external mixer's faders");
        rig.send(Command::SetTrim { deck: 0, gain: 0.5 });
        rig.send(Command::SetEqKill { deck: 1, band: Band::Low, kill: true });
        rig.send(Command::SetUnitTo { to: UnitTo { master: true, decks: [false; 4] } });
        rig.run(0.5);
        let [a, b] = record_pairs(&mut rig, 1.0);
        let most = |heard: &[f32]| heard.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        let (a, b, gated) = (most(&a), most(&b), share(&a, 0.01));
        if channel {
            assert!((a - 0.25).abs() < 1e-3 && b < 0.05 && gated > 0.3, "{a} {b} {gated}");
        } else {
            assert!((a - 0.5).abs() < 1e-5 && (b - 0.25).abs() < 1e-5 && gated == 0.0, "{a} {b} {gated}");
        }
    }
}

#[test]
fn an_echo_on_a_deck_rings_on_once_its_fader_is_down() {
    let mut rig = Rig::new();
    rig.send(Command::LoadTrack { deck: 0, track: sine_track(10.0, 0.5) });
    rig.send(Command::SetPlaying { deck: 0, playing: true });
    put(&mut rig, EffectKind::Echo, 0.5);
    rig.send(to_decks([true, false, false, false]));
    rig.run(1.0);
    rig.send(Command::SetVolume { deck: 0, gain: 0.0 });
    rig.run(0.05);
    let tail = record(&mut rig, 0.3);
    assert!(share(&tail, 0.01) < 0.5, "the echo rings on");

    let mut dry = Rig::new();
    dry.send(Command::LoadTrack { deck: 0, track: sine_track(10.0, 0.5) });
    dry.send(Command::SetPlaying { deck: 0, playing: true });
    dry.run(1.0);
    dry.send(Command::SetVolume { deck: 0, gain: 0.0 });
    dry.run(0.05);
    assert_eq!(share(&record(&mut dry, 0.3), 1e-4), 1.0, "without it, silence");
}

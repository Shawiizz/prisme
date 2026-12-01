//! The unit of effects of the software mixer: played on the master's music or on the decks
//! chosen together, after their faders.

mod common;

use common::{constant_track, sine_track, Rig, BLOCK, SR};
use prisme_engine::{Chain, Command, EffectKind, UnitTo};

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

//! The effects of a deck's pads, each played while its pad is held.

mod common;

use common::{constant_track, Rig, BLOCK, SR};
use prisme_engine::{BeatGrid, Command, PadEffect, PadKind};

/// Pads of deck A: a roll, a cut, one to leave by.
const ROLL: usize = 0;
const TRANS: usize = 8;
const AWAY: usize = 7;

fn hold(rig: &mut Rig, pad: usize, kind: PadKind, beats: f32) {
    let effect = Some(PadEffect { kind, beats, level: 0.5, value: 0.0 });
    rig.send(Command::SetPadFx { deck: 0, pad, effect });
}

fn let_go(rig: &mut Rig, pad: usize) {
    rig.send(Command::SetPadFx { deck: 0, pad, effect: None });
}

/// A rig playing a track of a steady level on deck A, at 120 BPM.
fn steady() -> Rig {
    let mut rig = Rig::new();
    rig.send(Command::LoadTrack { deck: 0, track: constant_track(20.0, 0.5) });
    rig.send(Command::SetBeatGrid { deck: 0, grid: Some(BeatGrid::steady(120.0, 0.0, true)) });
    rig.send(Command::SetPlaying { deck: 0, playing: true });
    rig.run(1.0);
    rig
}

/// The share of about `seconds` of the left output that is silent.
fn silent_share(rig: &mut Rig, seconds: f64) -> f32 {
    let blocks = (seconds * SR as f64 / BLOCK as f64) as usize;
    let mut silent = 0;
    for _ in 0..blocks {
        rig.run(BLOCK as f64 / SR as f64);
        silent += rig.output().iter().step_by(2).filter(|v| v.abs() < 0.01).count();
    }
    silent as f32 / (blocks * BLOCK) as f32
}

#[test]
fn a_pad_is_heard_while_held_and_the_track_goes_on_underneath() {
    let mut rig = steady();
    hold(&mut rig, TRANS, PadKind::Trans, 0.5);
    let cut = silent_share(&mut rig, 2.0);
    assert!((cut - 0.5).abs() < 0.05, "{cut}");
    assert_eq!(rig.deck(0).pad_fx, 1 << TRANS);
    let_go(&mut rig, TRANS);
    rig.run(0.1);
    assert_eq!(silent_share(&mut rig, 1.0), 0.0);
    let deck = rig.deck(0);
    assert_eq!(deck.pad_fx, 0);
    assert!((deck.position_s - 4.1).abs() < 0.05, "{}", deck.position_s);
}

#[test]
fn one_to_leave_by_lets_the_others_go() {
    let mut rig = steady();
    hold(&mut rig, ROLL, PadKind::Roll, 0.5);
    hold(&mut rig, TRANS, PadKind::Trans, 0.5);
    rig.run(0.1);
    assert_eq!(rig.deck(0).pad_fx, 1 << ROLL | 1 << TRANS);
    hold(&mut rig, AWAY, PadKind::EchoOut, 0.5);
    rig.run(0.1);
    assert_eq!(rig.deck(0).pad_fx, 1 << AWAY);
}

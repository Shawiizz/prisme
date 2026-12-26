//! Decks added and removed as the others play.

mod common;

use common::{constant_track, sine_track, Rig, BLOCK, SR};
use prisme_engine::{Command, Garbage, MAX_DECKS};

const BLOCK_S: f64 = BLOCK as f64 / SR as f64;

fn play(rig: &mut Rig, deck: usize, track: std::sync::Arc<prisme_media::TrackAudio>) {
    rig.send(Command::LoadTrack { deck, track });
    rig.send(Command::SetPlaying { deck, playing: true });
}

/// The left channel of the next `blocks` blocks.
fn heard(rig: &mut Rig, blocks: usize) -> Vec<f32> {
    let mut left = Vec::new();
    for _ in 0..blocks {
        rig.run(BLOCK_S);
        left.extend(rig.output().iter().step_by(2));
    }
    left
}

fn largest_step(signal: &[f32]) -> f32 {
    signal.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max)
}

#[test]
fn the_decks_that_play_do_not_hear_of_those_that_come_and_go() {
    let run = |changing: bool| {
        let mut rig = Rig::new();
        play(&mut rig, 0, sine_track(10.0, 0.4));
        rig.run(0.5);
        let mut left = heard(&mut rig, 10);
        for change in [Rig::add_deck, Rig::add_deck, Rig::remove_deck, Rig::remove_deck] {
            if changing {
                change(&mut rig);
            }
            left.extend(heard(&mut rig, 10));
        }
        (left, rig.deck(0).position_s)
    };
    assert!(run(true) == run(false), "to the sample");
}

#[test]
fn a_deck_added_plays_and_one_removed_fades_out() {
    let mut rig = Rig::new();
    rig.run(0.1);
    rig.add_deck();
    rig.add_deck();
    rig.run(BLOCK_S);
    assert_eq!(rig.controller.status().deck_count, 4);
    play(&mut rig, 3, constant_track(10.0, 0.5));
    let level = heard(&mut rig, 100).last().copied().unwrap();
    assert!(level > 0.2, "{level}");

    rig.remove_deck();
    let going = heard(&mut rig, 3);
    assert!(largest_step(&going) < 2.0 * level / BLOCK as f32, "no click");
    assert_eq!(going.last(), Some(&0.0));
    assert_eq!(rig.controller.status().deck_count, 3);
    assert!(rig.controller.take_garbage().iter().any(|g| matches!(g, Garbage::Deck(_))), "freed there");
}

#[test]
fn a_deck_removed_then_added_at_once_comes_as_new() {
    let mut rig = Rig::new();
    play(&mut rig, 1, constant_track(10.0, 0.5));
    rig.send(Command::SetSyncLeader { deck: Some(1) });
    rig.run(0.5);
    rig.remove_deck();
    rig.add_deck();
    rig.run(0.1);
    let deck = rig.deck(1);
    assert!(!deck.loaded && !deck.playing && !deck.sync.leader);
}

#[test]
fn the_first_deck_stays_and_there_are_never_more_than_all() {
    let mut rig = Rig::new();
    (0..4).for_each(|_| rig.remove_deck());
    rig.run(0.1);
    assert_eq!(rig.controller.status().deck_count, 1);
    (0..5).for_each(|_| rig.add_deck());
    rig.run(0.1);
    assert_eq!(rig.controller.status().deck_count, MAX_DECKS);
}

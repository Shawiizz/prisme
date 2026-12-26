//! Where the decks are heard: an external mixer or the software mixer with headphones.

mod common;

use common::{constant_track, Rig};
use prisme_engine::{ChannelSet, Command, CrossfaderSide, DeckRoute, MixMode, OutputRouting};

/// Deck 1 plays a constant 0.5, deck 2 a constant 0.25, on a 4-output device.
fn two_playing_decks(mode: MixMode) -> Rig {
    let mut rig = Rig::with_outputs(4);
    let routing = match mode {
        MixMode::External => OutputRouting::external([Some(0), Some(2), Some(4), Some(6)], ChannelSet::NONE),
        MixMode::Internal => OutputRouting::default(),
    };
    rig.send(Command::SetRouting { routing });
    for (deck, level) in [(0, 0.5), (1, 0.25)] {
        rig.send(Command::LoadTrack { deck, track: constant_track(10.0, level) });
        rig.send(Command::Seek { deck, seconds: 1.0 });
        rig.send(Command::SetPlaying { deck, playing: true });
    }
    rig.send(Command::SetCrossfaderSide { deck: 0, side: CrossfaderSide::Left });
    rig.send(Command::SetCrossfaderSide { deck: 1, side: CrossfaderSide::Right });
    rig
}

#[track_caller]
fn assert_frame(actual: &[f32], expected: [f32; 4]) {
    let close = actual.iter().zip(expected).all(|(a, e)| (a - e).abs() < 1e-4);
    assert!(close, "{actual:?} instead of {expected:?}");
}

#[test]
fn with_an_external_mixer_each_deck_has_its_outputs_untouched() {
    let mut rig = two_playing_decks(MixMode::External);
    rig.send(Command::SetCrossfader { position: -1.0 });
    rig.send(Command::SetVolume { deck: 0, gain: 0.2 });
    rig.run(0.05);
    assert_frame(rig.output_frame(), [0.5, 0.5, 0.25, 0.25]);
}

#[test]
fn the_software_mixer_mixes_the_master_and_feeds_the_headphones() {
    let mut rig = two_playing_decks(MixMode::Internal);
    rig.send(Command::SetCrossfader { position: -1.0 });
    rig.send(Command::SetDeckCue { deck: 1, enabled: true });
    rig.run(0.05);
    // deck 2 is faded out of the master but cued in the headphones
    assert_frame(rig.output_frame(), [0.5, 0.5, 0.25, 0.25]);

    rig.send(Command::SetCueMix { mix: 1.0 });
    rig.send(Command::SetHeadphoneGain { gain: 0.5 });
    rig.run(0.05);
    assert_frame(rig.output_frame(), [0.5, 0.5, 0.25, 0.25]);

    rig.send(Command::SetCrossfader { position: 0.0 });
    rig.send(Command::SetDeckCue { deck: 1, enabled: false });
    rig.send(Command::SetCueMix { mix: 0.0 });
    rig.run(0.05);
    let half = std::f32::consts::FRAC_1_SQRT_2;
    let master = 0.5 * half + 0.25 * half;
    assert_frame(rig.output_frame(), [master, master, 0.0, 0.0]);
}

#[test]
fn each_deck_reports_its_level() {
    let mut rig = two_playing_decks(MixMode::External);
    rig.run(0.05);
    assert!((rig.deck(0).peak - 0.5).abs() < 1e-4);
    assert!((rig.deck(1).peak - 0.25).abs() < 1e-4);
}

#[test]
fn a_stopped_deck_is_silent_not_frozen_on_its_last_sample() {
    let mut rig = two_playing_decks(MixMode::External);
    rig.run(0.05);
    assert_frame(rig.output_frame(), [0.5, 0.5, 0.25, 0.25]);
    rig.send(Command::SetPlaying { deck: 0, playing: false });
    rig.run(0.05);
    assert_frame(rig.output_frame(), [0.0, 0.0, 0.25, 0.25]);
}

#[test]
fn a_bus_is_played_on_every_pair_it_is_cabled_to() {
    let mut rig = Rig::with_outputs(6);
    let routing = OutputRouting {
        master: ChannelSet::pairs([0, 4]),
        headphones: ChannelSet::pairs([2, 4]),
        ..OutputRouting::default()
    };
    rig.send(Command::SetRouting { routing });
    rig.send(Command::LoadTrack { deck: 0, track: constant_track(10.0, 0.5) });
    rig.send(Command::SetPlaying { deck: 0, playing: true });
    rig.send(Command::SetDeckCue { deck: 0, enabled: true });
    rig.send(Command::SetCueMix { mix: 0.0 });
    rig.run(0.1);
    let frame = rig.output_frame().to_vec();
    assert_eq!(frame.len(), 6);
    // the master twice, the headphones on a pair of the master's too: both add up there
    assert!((frame[0] - 0.5).abs() < 1e-4 && (frame[1] - 0.5).abs() < 1e-4, "{frame:?}");
    assert!((frame[2] - 0.5).abs() < 1e-4, "the cued deck in the headphones: {frame:?}");
    assert!((frame[4] - 1.0).abs() < 1e-4, "master and cue on the shared pair: {frame:?}");
}

#[test]
fn each_deck_chooses_the_software_mixer_or_a_pair_of_its_own() {
    let mut rig = Rig::with_outputs(6);
    let mut routing = OutputRouting { headphones: ChannelSet::NONE, ..OutputRouting::default() };
    routing.decks[1] = DeckRoute { mixer: false, direct: ChannelSet::pair(4), channel: false };
    rig.send(Command::SetRouting { routing });
    for (deck, level) in [(0, 0.5), (1, 0.25)] {
        rig.send(Command::LoadTrack { deck, track: constant_track(10.0, level) });
        rig.send(Command::SetPlaying { deck, playing: true });
    }
    rig.send(Command::SetCrossfaderSide { deck: 0, side: CrossfaderSide::Left });
    rig.send(Command::SetCrossfader { position: 0.0 });
    rig.send(Command::SetVolume { deck: 1, gain: 0.0 });
    rig.run(0.1);
    let half = std::f32::consts::FRAC_1_SQRT_2;
    assert_frame6(rig.output_frame(), [0.5 * half, 0.5 * half, 0.0, 0.0, 0.25, 0.25]);
}

#[test]
fn a_deck_is_both_on_the_software_mixer_and_on_a_pair_of_its_own_if_cabled_to_both() {
    let mut rig = Rig::with_outputs(6);
    let mut routing = OutputRouting { headphones: ChannelSet::NONE, ..OutputRouting::default() };
    routing.decks[0].direct = ChannelSet::pairs([2, 4]);
    rig.send(Command::SetRouting { routing });
    rig.send(Command::LoadTrack { deck: 0, track: constant_track(10.0, 0.5) });
    rig.send(Command::SetPlaying { deck: 0, playing: true });
    rig.run(0.1);
    assert_frame6(rig.output_frame(), [0.5, 0.5, 0.5, 0.5, 0.5, 0.5]);
}

#[test]
fn a_mute_glides_as_fast_on_two_pairs_as_on_one() {
    let run = |direct: ChannelSet| {
        let mut rig = Rig::with_outputs(4);
        let mut routing = OutputRouting::external([None; 4], ChannelSet::NONE);
        routing.decks[0] = DeckRoute { mixer: false, direct, channel: false };
        rig.send(Command::SetRouting { routing });
        rig.send(Command::LoadTrack { deck: 0, track: constant_track(10.0, 0.5) });
        rig.send(Command::SetPlaying { deck: 0, playing: true });
        rig.run(0.05);
        rig.send(Command::SetMute { deck: 0, muted: true });
        rig.run(0.01);
        rig.output_frame().to_vec()
    };
    let one = run(ChannelSet::pair(0));
    let two = run(ChannelSet::pairs([0, 2]));
    assert!(one[0] > 0.0 && one[0] < 0.5, "still gliding: {one:?}");
    assert!((two[0] - one[0]).abs() < 1e-5 && (two[2] - one[0]).abs() < 1e-5, "{two:?} against {one:?}");
}

#[test]
fn the_input_of_a_decks_turntable_can_move_while_the_audio_runs() {
    let mut rig = Rig::with_channels(8, 2);
    rig.set_input_level(0, 0.3);
    rig.set_input_level(1, 0.3);
    rig.set_input_level(4, -0.2);
    rig.set_input_level(5, -0.2);
    rig.send(Command::SetPassthrough { deck: 0, enabled: true });
    rig.send(Command::SetRouting {
        routing: OutputRouting::external([Some(0), None, None, None], ChannelSet::NONE),
    });
    rig.run(0.1);
    assert!((rig.output_frame()[0] - 0.3).abs() < 1e-4, "{:?}", rig.output_frame());
    rig.send(Command::SetDeckInput { deck: 0, inputs: ChannelSet::pair(4) });
    rig.run(0.1);
    assert!((rig.output_frame()[0] + 0.2).abs() < 1e-4, "{:?}", rig.output_frame());
    rig.send(Command::SetDeckInput { deck: 0, inputs: ChannelSet::NONE });
    rig.run(0.1);
    assert_eq!(rig.output_frame()[0], 0.0, "no turntable, nothing to pass through");
}

#[track_caller]
fn assert_frame6(actual: &[f32], expected: [f32; 6]) {
    let close = actual.iter().zip(expected).all(|(a, e)| (a - e).abs() < 1e-4);
    assert!(close, "{actual:?} instead of {expected:?}");
}

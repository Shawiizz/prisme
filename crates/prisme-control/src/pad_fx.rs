//! The effects of a deck's pads, each with its own length and level, where rekordbox has them: two
//! banks of eight pads, and eight more in each under shift.

use crate::label::Label;
use crate::labels::beats_text;

/// The pads of effects.
pub const PAD_EFFECTS: usize = 32;

/// What a pad of effects plays.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PadFxKind {
    /// The deck's own roll, its track going on underneath.
    SlipLoop,
    Roll,
    ReverseRoll,
    Trans,
    Crush,
    Sweep,
    Filter,
    Flanger,
    DubEcho,
    MultiTap,
    Echo,
    Space,
    Reverb,
    /// Three to leave the track by: they put the other effects off.
    Brake,
    Backspin,
    EchoOut,
}

/// An effect on its pad.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PadFx {
    pub kind: PadFxKind,
    /// Its length in beats, for one on the beat.
    pub beats: Option<f64>,
    /// How much of it is heard, 0..1: alone from the middle on.
    pub level: f32,
    /// Its colour, or the size of its room, 0..1.
    pub value: f32,
}

const fn timed(kind: PadFxKind, beats: f64, level: f32) -> PadFx {
    PadFx { kind, beats: Some(beats), level, value: 0.0 }
}

const fn coloured(kind: PadFxKind, value: f32) -> PadFx {
    PadFx { kind, beats: None, level: 1.0, value }
}

/// The effect of each pad: the first bank's, those under its shift, then the second's.
pub const PAD_FX: [PadFx; PAD_EFFECTS] = [
    timed(PadFxKind::Roll, 0.5, 0.5),
    coloured(PadFxKind::Sweep, 0.8),
    timed(PadFxKind::Flanger, 16.0, 0.7),
    timed(PadFxKind::Brake, 0.75, 1.0),
    timed(PadFxKind::Echo, 0.25, 0.3),
    timed(PadFxKind::Echo, 0.5, 0.3),
    PadFx { kind: PadFxKind::Reverb, beats: None, level: 0.3, value: 0.5 },
    timed(PadFxKind::EchoOut, 0.5, 1.0),
    // shift
    timed(PadFxKind::Trans, 0.5, 0.5),
    coloured(PadFxKind::Crush, 0.4),
    timed(PadFxKind::Filter, 4.0, 1.0),
    timed(PadFxKind::Backspin, 4.0, 1.0),
    timed(PadFxKind::MultiTap, 0.125, 0.3),
    coloured(PadFxKind::DubEcho, 0.3),
    coloured(PadFxKind::Space, 0.3),
    timed(PadFxKind::EchoOut, 1.0, 1.0),
    // the second bank
    timed(PadFxKind::SlipLoop, 0.0625, 1.0),
    timed(PadFxKind::SlipLoop, 0.125, 1.0),
    timed(PadFxKind::SlipLoop, 0.25, 1.0),
    timed(PadFxKind::SlipLoop, 0.5, 1.0),
    timed(PadFxKind::ReverseRoll, 0.0625, 0.5),
    timed(PadFxKind::ReverseRoll, 0.125, 0.5),
    timed(PadFxKind::ReverseRoll, 0.25, 0.5),
    timed(PadFxKind::ReverseRoll, 0.5, 0.5),
    // shift
    timed(PadFxKind::Trans, 0.0625, 0.5),
    timed(PadFxKind::Trans, 0.125, 0.5),
    timed(PadFxKind::Trans, 0.25, 0.5),
    timed(PadFxKind::Trans, 0.5, 0.5),
    timed(PadFxKind::MultiTap, 0.0625, 0.5),
    timed(PadFxKind::MultiTap, 0.125, 0.5),
    timed(PadFxKind::MultiTap, 0.25, 0.5),
    timed(PadFxKind::MultiTap, 0.5, 0.5),
];

impl PadFx {
    /// What its pad is called, as short as on a controller.
    pub fn name(&self) -> &'static str {
        match self.kind {
            PadFxKind::SlipLoop => "SLIP LOOP",
            PadFxKind::Roll => "ROLL",
            PadFxKind::ReverseRoll => "REV ROLL",
            PadFxKind::Trans => "TRANS",
            PadFxKind::Crush => "CRUSH",
            PadFxKind::Sweep => "SWEEP",
            PadFxKind::Filter => "FILTER",
            PadFxKind::Flanger => "FLANGER",
            PadFxKind::DubEcho => "DUB ECHO",
            PadFxKind::MultiTap => "MT DELAY",
            PadFxKind::Echo => "ECHO",
            PadFxKind::Space => "SPACE",
            PadFxKind::Reverb => "REVERB",
            PadFxKind::Brake => "V.BRAKE",
            PadFxKind::Backspin => "BACKSPIN",
            PadFxKind::EchoOut => "ECHO OUT",
        }
    }

    pub(crate) fn label(&self) -> Label {
        let label = Label::new(match self.kind {
            PadFxKind::SlipLoop => "slip loop {beats}",
            PadFxKind::Roll => "roll {beats}",
            PadFxKind::ReverseRoll => "reverse roll {beats}",
            PadFxKind::Trans => "trans {beats}",
            PadFxKind::Crush => "crush",
            PadFxKind::Sweep => "sweep",
            PadFxKind::Filter => "filter {beats}",
            PadFxKind::Flanger => "flanger {beats}",
            PadFxKind::DubEcho => "dub echo",
            PadFxKind::MultiTap => "multi-tap delay {beats}",
            PadFxKind::Echo => "echo {beats}",
            PadFxKind::Space => "space",
            PadFxKind::Reverb => "reverb",
            PadFxKind::Brake => "vinyl brake {beats}",
            PadFxKind::Backspin => "backspin {beats}",
            PadFxKind::EchoOut => "echo out {beats}",
        });
        match self.beats {
            Some(beats) => label.with("beats", beats_text(beats)),
            None => label,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_label_tells_the_beats_of_an_effect_that_has_some() {
        for effect in PAD_FX {
            let text = effect.label().english();
            assert!(!text.contains('{'), "{text}");
            assert_eq!(effect.label().key.contains("{beats}"), effect.beats.is_some(), "{text}");
        }
        assert_eq!(PAD_FX[3].label().english(), "vinyl brake 3/4");
    }
}

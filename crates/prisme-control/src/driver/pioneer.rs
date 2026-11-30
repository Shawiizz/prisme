//! Pioneer DDJ controllers.

use super::{meter_scale, Driver, Level, Out, Shown, Shows};
use crate::message::Control;

pub(super) fn driver(model: &str) -> Option<Box<dyn Driver>> {
    match model {
        "Pioneer DDJ-SB2" => Some(Box::new(DdjSb2)),
        _ => None,
    }
}

pub(super) fn shows(model: &str) -> Shows {
    match model {
        "Pioneer DDJ-SB2" => Shows { meters: usize::from(DdjSb2::DECKS), screens: Vec::new() },
        _ => Shows::default(),
    }
}

/// The DDJ-SB2: a meter per deck, on the controller 2 of its channel.
struct DdjSb2;

impl DdjSb2 {
    const DECKS: u8 = 4;
    /// The meter's value at full scale; its red LED lights from 119, for a deck that clips.
    const FULL: f32 = 117.0;
    const CLIP: u8 = 119;

    fn meter(deck: u8) -> Control {
        Control::control_change(deck, 2)
    }
}

impl Driver for DdjSb2 {
    fn open(&mut self, out: &mut dyn Out) {
        // asks the positions of its knobs and faders
        out.send(&[0x9b, 0x09, 0x7f]);
    }

    fn close(&mut self, out: &mut dyn Out) {
        // back on decks 1 and 2, their lights off, and the meters at silence
        out.send(&[0x90, 0x72, 0x7f]);
        out.send(&[0x91, 0x72, 0x7f]);
        for deck in 0..Self::DECKS {
            out.light(Self::meter(deck), 0);
        }
    }

    fn show(&mut self, shown: &dyn Shown, out: &mut dyn Out) {
        for deck in 0..Self::DECKS {
            let level = Level::Deck(usize::from(deck));
            let value = match shown.level(level) {
                _ if shown.clipping(level) => Self::CLIP,
                Some(peak) => (meter_scale(peak) * Self::FULL) as u8,
                None => 0,
            };
            out.light(Self::meter(deck), value);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::driver::testing::{Sent, Showing};

    #[test]
    fn the_sb2_asks_its_faders_and_shows_each_decks_level() {
        let mut sb2 = driver("Pioneer DDJ-SB2").unwrap();
        let mut sent = Sent::default();
        sb2.open(&mut sent);
        assert_eq!(sent.messages, [vec![0x9b, 0x09, 0x7f]]);
        let shown = Showing {
            levels: [(0, 1.0), (1, 0.0), (2, 1.0)].into(),
            clipping: vec![2],
            ..Default::default()
        };
        sb2.show(&shown, &mut sent);
        let meter = |deck| Control::control_change(deck, 2);
        assert_eq!(sent.lights, [(meter(0), 117), (meter(1), 0), (meter(2), 119), (meter(3), 0)]);
    }

    #[test]
    fn a_model_of_no_driver_has_none() {
        assert!(driver("Pioneer DDJ-400").is_none());
    }
}

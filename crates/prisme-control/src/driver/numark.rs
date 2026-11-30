//! Numark controllers with screens on their jog wheels.

use super::{meter_scale, Driver, Level, Out, Shown};
use crate::message::Control;
use crate::source::Measure;

pub(super) fn driver(model: &str) -> Option<Box<dyn Driver>> {
    match model {
        "Numark Mixtrack Platinum" => Some(Box::new(MixtrackPlatinum::default())),
        _ => None,
    }
}

const DECKS: u8 = 4;

/// The Mixtrack Platinum: in each jog wheel, a screen (the tempo, the time played, the track's
/// length), a ring of the place in the track and a spinner turning as a record; the main
/// output's meters between the decks.
#[derive(Default)]
struct MixtrackPlatinum {
    /// The numbers each screen was last sent: tempo, length, time played.
    shown: [[Option<i64>; 3]; DECKS as usize],
}

/// What a screen shows, by the number of its message.
#[derive(Clone, Copy)]
enum Screen {
    /// Hundredths of a beat per minute.
    Bpm = 1,
    /// Milliseconds, the last one before the track's end.
    Length = 3,
    /// Milliseconds played.
    Played = 4,
}

impl MixtrackPlatinum {
    /// The meters' value at full scale; their top LED lights at 81, for a level that clips.
    const FULL: f32 = 80.0;
    const CLIP: u8 = 81;
    /// The steps of the ring and of the spinner; the spinner's first is 64.
    const STEPS: f64 = 52.0;
    const SPINNER: u8 = 64;

    fn ring(deck: u8) -> Control {
        Control::control_change(deck, 0x3f)
    }

    fn spinner(deck: u8) -> Control {
        Control::control_change(deck, 0x06)
    }

    fn meter(side: u8) -> Control {
        Control::control_change(15, 0x44 + side)
    }

    /// The message showing `number` on a screen of `deck` (0 for deck A): its digits in
    /// nibbles from the most significant, the first telling its sign; a tempo in six.
    fn screen_message(deck: u8, screen: Screen, number: i64) -> Vec<u8> {
        let bits = number as i32 as u32;
        let mut nibbles: Vec<u8> = (0..8).rev().map(|n| (bits >> (4 * n)) as u8 & 0x0f).collect();
        nibbles[0] = if number < 0 { 0x07 } else { 0x08 };
        if let Screen::Bpm = screen {
            nibbles.drain(..2);
        }
        let mut message = vec![0xf0, 0x00, 0x20, 0x7f, deck + 1, screen as u8];
        message.extend(nibbles);
        message.push(0xf7);
        message
    }

    /// The screens of `deck` showing its track, each sent again only when its number changed.
    fn show_screens(&mut self, deck: u8, shown: &dyn Shown, out: &mut dyn Out) {
        let measure = |m| shown.measure(usize::from(deck), m);
        let numbers = [
            (Screen::Bpm, measure(Measure::Bpm).map(|bpm| (bpm * 100.0).round() as i64)),
            (Screen::Length, measure(Measure::Duration).map(|s| ((s * 1000.0) as i64).max(1) - 1)),
            (Screen::Played, measure(Measure::Elapsed).map(|s| (s * 1000.0).round() as i64)),
        ];
        for (at, (screen, number)) in numbers.into_iter().enumerate() {
            let Some(number) = number else { continue };
            let last = &mut self.shown[usize::from(deck)][at];
            if *last != Some(number) {
                *last = Some(number);
                out.send(&Self::screen_message(deck, screen, number));
            }
        }
    }
}

impl Driver for MixtrackPlatinum {
    fn open(&mut self, out: &mut dyn Out) {
        // out of the demo the controller plays by itself
        out.send(&[0xf0, 0x00, 0x01, 0x3f, 0x7f, 0x3a, 0x60, 0x00, 0x04, 0x04, 0x01, 0x00, 0x00, 0xf7]);
        for deck in 0..DECKS {
            // the tempo's arrows off, the jog wheel's light on
            out.send(&[0x80 | deck, 0x0a, 0x00]);
            out.send(&[0x80 | deck, 0x09, 0x00]);
            out.send(&[0x90 | deck, 0x07, 0x7f]);
        }
        for side in 0..2 {
            out.light(Self::meter(side), 0);
        }
    }

    fn close(&mut self, out: &mut dyn Out) {
        for deck in 0..DECKS {
            out.light(Self::ring(deck), 0);
            out.light(Self::spinner(deck), 0);
            out.send(&[0x80 | deck, 0x0a, 0x00]);
            out.send(&[0x80 | deck, 0x09, 0x00]);
            out.send(&[0x80 | deck, 0x07, 0x00]);
        }
        // the effects' keys dim
        for message in [[0x98, 0x01, 0x01], [0x98, 0x02, 0x01], [0x99, 0x01, 0x01], [0x99, 0x02, 0x01]] {
            out.send(&message);
        }
        for side in 0..2 {
            out.light(Self::meter(side), 0);
        }
        // back to its demo
        out.send(&[0xf0, 0x00, 0x20, 0x7f, 0x02, 0xf7]);
    }

    fn show(&mut self, shown: &dyn Shown, out: &mut dyn Out) {
        for deck in 0..DECKS {
            let measure = |m| shown.measure(usize::from(deck), m);
            let steps = |share: f64| (share * Self::STEPS).round() as u8;
            out.light(Self::ring(deck), measure(Measure::Position).map_or(0, steps));
            out.light(Self::spinner(deck), Self::SPINNER + measure(Measure::Turn).map_or(0, steps));
            self.show_screens(deck, shown, out);
        }
        for (side, level) in [(0, Level::MainLeft), (1, Level::MainRight)] {
            let value = match shown.level(level) {
                _ if shown.clipping(level) => Self::CLIP,
                Some(peak) => (meter_scale(peak) * Self::FULL) as u8,
                None => 0,
            };
            out.light(Self::meter(side), value);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::driver::testing::{Sent, Showing};

    #[test]
    fn its_screens_show_the_numbers_as_its_script_sends_them() {
        let message = MixtrackPlatinum::screen_message;
        // 128.50 BPM: 12850 = 0x3232, in six nibbles
        assert_eq!(message(0, Screen::Bpm, 12850), [0xf0, 0, 0x20, 0x7f, 1, 1, 0, 0, 3, 2, 3, 2, 0xf7]);
        // 3 min 20 s, less a millisecond: 199999 = 0x30d3f, the sign nibble first
        assert_eq!(
            message(1, Screen::Length, 199_999),
            [0xf0, 0, 0x20, 0x7f, 2, 3, 8, 0, 0, 3, 0, 0xd, 3, 0xf, 0xf7]
        );
        assert_eq!(message(3, Screen::Played, -1)[6], 0x07);
    }

    #[test]
    fn a_screen_is_sent_again_only_when_its_number_changes() {
        let mut platinum = MixtrackPlatinum::default();
        let mut shown = Showing::default();
        shown.measures.insert((0, Measure::Bpm), 128.0);
        let mut sent = Sent::default();
        platinum.show(&shown, &mut sent);
        platinum.show(&shown, &mut sent);
        let screens = |sent: &Sent| sent.messages.iter().filter(|m| m[0] == 0xf0).count();
        assert_eq!(screens(&sent), 1);
        shown.measures.insert((0, Measure::Bpm), 128.5);
        platinum.show(&shown, &mut sent);
        assert_eq!(screens(&sent), 2);
    }

    #[test]
    fn its_rings_show_the_place_in_the_track_and_the_records_turn() {
        let mut platinum = MixtrackPlatinum::default();
        let mut shown = Showing::default();
        shown.measures.insert((1, Measure::Position), 0.5);
        shown.measures.insert((1, Measure::Turn), 0.25);
        let mut sent = Sent::default();
        platinum.show(&shown, &mut sent);
        let lit = |control| sent.lights.iter().find(|(c, _)| *c == control).map(|(_, v)| *v);
        assert_eq!(lit(MixtrackPlatinum::ring(1)), Some(26));
        assert_eq!(lit(MixtrackPlatinum::spinner(1)), Some(64 + 13));
        assert_eq!(lit(MixtrackPlatinum::ring(0)), Some(0));
    }
}

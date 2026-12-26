//! Pioneer DDJ controllers.

use super::models::pioneer::{DDJ_FLX10_POSITIONS, MODELS};
use super::{messages, meter_scale, Driver, Level, Out, Shown, Shows};
use crate::message::Control;
use crate::source::Measure;

pub(super) fn driver(model: &str) -> Option<Box<dyn Driver>> {
    match model {
        "Pioneer DDJ-SB2" => Some(Box::new(DdjSb2)),
        "Pioneer DDJ-FLX4" => {
            messages::driver(MODELS, model).map(|sending| Box::new(DdjFlx4 { sending }) as Box<dyn Driver>)
        }
        "Pioneer DDJ-FLX10" => Some(Box::new(DdjFlx10)),
        _ => None,
    }
}

pub(super) fn shows(model: &str) -> Shows {
    match model {
        "Pioneer DDJ-SB2" => Shows { meters: usize::from(DdjSb2::DECKS), screens: Vec::new() },
        "Pioneer DDJ-FLX10" => Shows { meters: 0, screens: DdjFlx10::SHOWN.to_vec() },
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

/// The DDJ-FLX4: it takes its pads to a mode once the key of that mode, pressed, is lit by what it
/// is sent; the key of the mode it leaves, it puts out by itself.
struct DdjFlx4 {
    /// What it is sent on opening, on closing and while it is open.
    sending: Box<dyn Driver>,
}

impl DdjFlx4 {
    const DECKS: u8 = 2;
    /// HOT CUE, PAD FX 1, BEAT JUMP and SAMPLER, then their second modes under shift: KEYBOARD,
    /// PAD FX 2, BEAT LOOP and KEY SHIFT.
    const MODES: [u8; 8] = [0x1b, 0x1e, 0x20, 0x22, 0x69, 0x6b, 0x6d, 0x6f];
}

impl Driver for DdjFlx4 {
    fn open(&mut self, out: &mut dyn Out) {
        self.sending.open(out);
    }

    fn close(&mut self, out: &mut dyn Out) {
        self.sending.close(out);
    }

    fn show(&mut self, shown: &dyn Shown, out: &mut dyn Out) {
        self.sending.show(shown, out);
    }

    fn key(&mut self, key: Control, out: &mut dyn Out) {
        if let Control::Note(key) = key {
            if key.channel < Self::DECKS && Self::MODES.contains(&key.number) {
                out.send(&[0x90 | key.channel, key.number, 0x7f]);
            }
        }
    }
}

/// The DDJ-FLX10: the display in each jog shows its deck's tempo, the time left and a mark
/// turning with the record, on the channel 16 of the messages it is sent.
struct DdjFlx10;

impl DdjFlx10 {
    const DECKS: u8 = 4;
    const SENT: u8 = 15;
    const SHOWN: [Measure; 3] = [Measure::Bpm, Measure::Remaining, Measure::Turn];
    /// The tempo, in tenths of a BPM, up to 999.9.
    const BPM: u8 = 0x14;
    /// The mark, in degrees.
    const MARK: u8 = 0x10;
    const CUE_POINT: u8 = 0x1c;
    /// The minutes then the seconds of each deck in turn.
    const TIME: u8 = 0x42;
    /// Of a 14-bit number, the controller of its low half.
    const LOW: u8 = 0x20;
    const RING: u8 = 0x09;
    const TIME_LEFT: u8 = 0x14;
    const HIDDEN: u8 = 0x5d;

    fn control(number: u8) -> Control {
        Control::control_change(Self::SENT, number)
    }

    /// `value` on the 14-bit number of `number` and the one below it.
    fn wide(out: &mut dyn Out, number: u8, value: u16) {
        out.light(Self::control(number), (value >> 7) as u8 & 0x7f);
        out.light(Self::control(number + Self::LOW), value as u8 & 0x7f);
    }

    fn note(out: &mut dyn Out, number: u8, value: u8) {
        out.send(&[0x90 | Self::SENT, number, value]);
    }
}

impl Driver for DdjFlx10 {
    fn open(&mut self, out: &mut dyn Out) {
        for deck in 0..Self::DECKS {
            out.send(&[0xb0 | Self::SENT, Self::RING + deck, 0x01]);
            Self::note(out, Self::HIDDEN + deck, 0x00);
            Self::note(out, Self::TIME_LEFT + deck, 0x7f);
            // no cue point on the display: Prisme shows its cues on the waveform
            Self::wide(out, Self::CUE_POINT + deck, 0x3fff);
        }
        out.send(DDJ_FLX10_POSITIONS);
    }

    fn close(&mut self, out: &mut dyn Out) {
        for deck in 0..Self::DECKS {
            out.send(&[0xb0 | Self::SENT, Self::RING + deck, 0x00]);
            Self::note(out, Self::HIDDEN + deck, 0x7f);
        }
    }

    fn show(&mut self, shown: &dyn Shown, out: &mut dyn Out) {
        for deck in 0..Self::DECKS {
            let measure = |measure| shown.measure(usize::from(deck), measure).unwrap_or(0.0);
            let bpm = (measure(Measure::Bpm) * 10.0).round().clamp(0.0, 9999.0) as u16;
            Self::wide(out, Self::BPM + deck, bpm);
            let mark = (measure(Measure::Turn).rem_euclid(1.0) * 360.0) as u16 % 360;
            Self::wide(out, Self::MARK + deck, mark);
            let left = measure(Measure::Remaining).max(0.0) as u32;
            out.light(Self::control(Self::TIME + 2 * deck), (left / 60).min(99) as u8);
            out.light(Self::control(Self::TIME + 2 * deck + 1), (left % 60) as u8);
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
    fn the_flx4_takes_its_pads_to_a_mode_once_its_key_is_answered() {
        let mut flx4 = driver("Pioneer DDJ-FLX4").unwrap();
        let mut sent = Sent::default();
        flx4.open(&mut sent);
        assert_eq!(sent.messages[0], [0x9f, 0x00, 0x7f], "what it is sent on opening goes too");
        let mut answers = |channel, number| {
            sent.messages.clear();
            flx4.key(Control::note(channel, number), &mut sent);
            std::mem::take(&mut sent.messages)
        };
        assert_eq!(answers(0, 0x1e), [[0x90, 0x1e, 0x7f]], "PAD FX 1 of deck 1");
        assert_eq!(answers(1, 0x6d), [[0x91, 0x6d, 0x7f]], "BEAT LOOP of deck 2");
        assert!(answers(0, 0x0b).is_empty(), "PLAY is lit by what it does");
        assert!(answers(7, 0x20).is_empty(), "a pad is not a mode");
    }

    #[test]
    fn a_ddj_opened_is_asked_where_its_controls_stand() {
        let asks = |model: &str| {
            let mut sent = Sent::default();
            driver(model).unwrap().open(&mut sent);
            sent.messages
                .into_iter()
                .filter(|m| m[0] == 0xf0 && m[8..] == [0, 3, 1, 0xf7])
                .collect::<Vec<_>>()
        };
        for (model, named) in [("Pioneer DDJ-FLX4", [4, 5]), ("Pioneer DDJ-FLX10", [4, 1])] {
            let request = [&[0xf0, 0, 0x40, 5, 0, 0][..], &named, &[0, 3, 1, 0xf7]].concat();
            assert_eq!(asks(model), [request], "{model}");
        }
    }

    #[test]
    fn the_flx10_shows_each_decks_tempo_time_left_and_mark_on_its_jog() {
        let mut flx10 = driver("Pioneer DDJ-FLX10").unwrap();
        let mut sent = Sent::default();
        flx10.open(&mut sent);
        assert!(sent.messages.contains(&vec![0xbf, 0x09, 0x01]), "deck 1's ring lit");
        assert!(sent.messages.contains(&vec![0x9f, 0x14, 0x7f]), "the time left");
        let mut shown = Showing::default();
        shown.measures.insert((1, Measure::Bpm), 128.06);
        shown.measures.insert((1, Measure::Turn), 2.75);
        shown.measures.insert((1, Measure::Remaining), 754.6);
        flx10.show(&shown, &mut sent);
        let at = |number| {
            sent.lights.iter().rev().find(|(c, _)| *c == Control::control_change(15, number)).unwrap().1
        };
        // 1281 tenths: 10 × 128 + 1
        assert_eq!((at(0x15), at(0x35)), (10, 1));
        // 270°: 2 × 128 + 14
        assert_eq!((at(0x11), at(0x31)), (2, 14));
        assert_eq!((at(0x44), at(0x45)), (12, 34));
        assert_eq!((at(0x14), at(0x34)), (0, 0), "deck 1 holds no track");
    }

    #[test]
    fn a_model_of_no_driver_has_none() {
        assert!(driver("Pioneer DDJ-400").is_none());
    }
}

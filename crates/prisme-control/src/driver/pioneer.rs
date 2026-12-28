//! Pioneer DDJ controllers.

use super::models::pioneer::{DDJ_FLX10_POSITIONS, MODELS};
use super::{messages, meter_scale, Driver, Level, Out, Shown, Shows};
use crate::message::Control;
use crate::source::Measure;

pub(super) fn driver(model: &str) -> Option<Box<dyn Driver>> {
    match model {
        "Pioneer DDJ-SB2" => Some(Box::new(DdjSb2)),
        "Pioneer DDJ-SB3" => messages::driver(MODELS, model)
            .map(|sending| Box::new(DdjSb3 { sending, sides: [(0, None), (1, None)] }) as Box<dyn Driver>),
        "Pioneer DDJ-FLX10" => Some(Box::new(DdjFlx10)),
        "Pioneer DDJ-800" | "Pioneer DDJ-1000" => messages::driver(MODELS, model)
            .map(|sending| Box::new(JogDisplays { sending }) as Box<dyn Driver>),
        _ => PadModes::of(model).map(|modes| Box::new(modes) as Box<dyn Driver>),
    }
}

pub(super) fn shows(model: &str) -> Shows {
    match model {
        "Pioneer DDJ-SB2" => Shows { meters: usize::from(DdjSb2::DECKS), screens: Vec::new() },
        "Pioneer DDJ-FLX10" | "Pioneer DDJ-800" | "Pioneer DDJ-1000" => {
            Shows { meters: 0, screens: DdjFlx10::SHOWN.to_vec() }
        }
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

/// A model that takes its pads to a mode once the key of that mode, pressed, is lit by what it is
/// sent; the key of the mode it leaves, it puts out by itself.
struct PadModes {
    /// What it is sent on opening, on closing and while it is open.
    sending: Box<dyn Driver>,
    decks: u8,
    modes: &'static [u8],
}

impl PadModes {
    /// The models, with their decks and the notes of their mode keys: HOT CUE, PAD FX 1, BEAT JUMP and
    /// SAMPLER, then their second modes under shift.
    const MODELS: [(&'static str, u8, &'static [u8]); 10] = [
        ("AlphaTheta DDJ-GRV6", 4, &Self::USUAL),
        ("Pioneer DDJ-FLX4", 2, &Self::USUAL),
        ("Pioneer DDJ-FLX6", 4, &Self::USUAL),
        ("Pioneer DDJ-REV1", 4, &Self::USUAL),
        ("Pioneer DDJ-REV7", 2, &Self::USUAL),
        ("Pioneer DDJ-SR", 4, &[0x1b, 0x1e, 0x20, 0x22, 0x69, 0x6b, 0x6d, 0x6f, 0x41]),
        ("Pioneer DDJ-SR2", 4, &[0x1b, 0x1e, 0x20, 0x22, 0x69, 0x6b, 0x6c, 0x6d, 0x6e]),
        ("Pioneer DDJ-SX", 4, &[0x1b, 0x1e, 0x20, 0x22, 0x69, 0x6b, 0x6d, 0x6f, 0x41]),
        ("Pioneer DDJ-SX2", 4, &Self::USUAL),
        // never 6a nor 6c: its pads would then delete cues and play effects
        ("Pioneer DDJ-SX3", 4, &[0x1b, 0x1e, 0x20, 0x22, 0x69, 0x6b, 0x6d, 0x6e, 0x6f]),
    ];
    const USUAL: [u8; 8] = [0x1b, 0x1e, 0x20, 0x22, 0x69, 0x6b, 0x6d, 0x6f];

    fn of(model: &str) -> Option<Self> {
        let &(_, decks, modes) = Self::MODELS.iter().find(|(name, ..)| *name == model)?;
        Some(Self { sending: messages::driver(MODELS, model)?, decks, modes })
    }
}

impl Driver for PadModes {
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
            if key.channel < self.decks && self.modes.contains(&key.number) {
                out.send(&[0x90 | key.channel, key.number, 0x7f]);
            }
        }
    }
}

/// The DDJ-SB3: a DECK key changes the deck of its side only once the controller is told that deck's
/// tempo, which its TRANS pads play at too.
struct DdjSb3 {
    sending: Box<dyn Driver>,
    /// The deck each side is on, and the tempo last told of it, in hundredths of a BPM.
    sides: [(u8, Option<u16>); 2],
}

impl DdjSb3 {
    const DECK_KEY: u8 = 0x72;

    fn tempo(deck: u8, hundredths: u16) -> [u8; 12] {
        let nibble = |at: u16| (hundredths >> (4 * at)) as u8 & 0x0f;
        let (a, b, c, d) = (nibble(3), nibble(2), nibble(1), nibble(0));
        [0xf0, 0x00, 0x20, 0x7f, 0x11 + deck, 0x00, 0x00, a, b, c, d, 0xf7]
    }
}

impl Driver for DdjSb3 {
    fn open(&mut self, out: &mut dyn Out) {
        self.sending.open(out);
        self.sides = [(0, None), (1, None)];
    }

    fn close(&mut self, out: &mut dyn Out) {
        self.sending.close(out);
    }

    fn show(&mut self, shown: &dyn Shown, out: &mut dyn Out) {
        self.sending.show(shown, out);
        for (deck, told) in &mut self.sides {
            let bpm = shown.measure(usize::from(*deck), Measure::Bpm).unwrap_or(0.0);
            let hundredths = (bpm * 100.0).round().clamp(0.0, f64::from(u16::MAX)) as u16;
            if *told != Some(hundredths) {
                *told = Some(hundredths);
                out.send(&Self::tempo(*deck, hundredths));
            }
        }
    }

    fn key(&mut self, key: Control, _out: &mut dyn Out) {
        if let Control::Note(key) = key {
            if key.number == Self::DECK_KEY && key.channel < 4 {
                self.sides[usize::from(key.channel % 2)] = (key.channel, None);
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
            let on = Display::of(shown, deck);
            Self::wide(out, Self::BPM + deck, on.tenths_of_bpm);
            Self::wide(out, Self::MARK + deck, on.degrees);
            out.light(Self::control(Self::TIME + 2 * deck), on.minutes);
            out.light(Self::control(Self::TIME + 2 * deck + 1), on.seconds);
        }
    }
}

/// The DDJ-1000 and the DDJ-800: the display in each jog shows its deck's tempo, the time left and a
/// mark turning with the record, on that deck's own channel.
struct JogDisplays {
    sending: Box<dyn Driver>,
}

impl JogDisplays {
    const DECKS: u8 = 4;
    /// The mark, in degrees.
    const MARK: u8 = 0x14;
    /// The tempo, in tenths of a BPM, up to 999.9.
    const BPM: u8 = 0x15;
    const CUE_POINT: u8 = 0x17;
    const MINUTES: u8 = 0x42;
    const SECONDS: u8 = 0x43;
    const TIME_LEFT: u8 = 0x44;
    const RING: u8 = 0x5b;
    const HIDDEN: u8 = 0x5d;

    fn wide(out: &mut dyn Out, deck: u8, number: u8, value: u16) {
        out.light(Control::control_change(deck, number), (value >> 7) as u8 & 0x7f);
        out.light(Control::control_change(deck, number + DdjFlx10::LOW), value as u8 & 0x7f);
    }
}

impl Driver for JogDisplays {
    fn open(&mut self, out: &mut dyn Out) {
        self.sending.open(out);
        for deck in 0..Self::DECKS {
            out.send(&[0x90 | deck, Self::HIDDEN, 0x00]);
            out.send(&[0x90 | deck, Self::RING, 0x01]);
            out.send(&[0x90 | deck, Self::TIME_LEFT, 0x7f]);
            // no cue point on the display: Prisme shows its cues on the waveform
            Self::wide(out, deck, Self::CUE_POINT, 0x3fff);
        }
    }

    fn close(&mut self, out: &mut dyn Out) {
        for deck in 0..Self::DECKS {
            out.send(&[0x90 | deck, Self::RING, 0x00]);
            out.send(&[0x90 | deck, Self::HIDDEN, 0x7f]);
        }
        self.sending.close(out);
    }

    fn show(&mut self, shown: &dyn Shown, out: &mut dyn Out) {
        self.sending.show(shown, out);
        for deck in 0..Self::DECKS {
            let on = Display::of(shown, deck);
            Self::wide(out, deck, Self::BPM, on.tenths_of_bpm);
            Self::wide(out, deck, Self::MARK, on.degrees);
            out.light(Control::note(deck, Self::MINUTES), on.minutes);
            out.light(Control::note(deck, Self::SECONDS), on.seconds);
        }
    }
}

/// What a display in a jog tells of its deck.
struct Display {
    tenths_of_bpm: u16,
    degrees: u16,
    minutes: u8,
    seconds: u8,
}

impl Display {
    fn of(shown: &dyn Shown, deck: u8) -> Self {
        let measure = |measure| shown.measure(usize::from(deck), measure).unwrap_or(0.0);
        let left = measure(Measure::Remaining).max(0.0) as u32;
        Self {
            tenths_of_bpm: (measure(Measure::Bpm) * 10.0).round().clamp(0.0, 9999.0) as u16,
            degrees: (measure(Measure::Turn).rem_euclid(1.0) * 360.0) as u16 % 360,
            minutes: (left / 60).min(99) as u8,
            seconds: (left % 60) as u8,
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
    fn the_sx_is_answered_its_mode_keys_on_its_four_decks() {
        let mut sx = driver("Pioneer DDJ-SX").unwrap();
        let mut sent = Sent::default();
        sx.key(Control::note(3, 0x22), &mut sent);
        assert_eq!(sent.messages, [[0x93, 0x22, 0x7f]], "SAMPLER of deck 4");
    }

    #[test]
    fn the_sb3_is_told_the_tempo_of_the_deck_each_side_is_on() {
        let mut sb3 = driver("Pioneer DDJ-SB3").unwrap();
        let mut sent = Sent::default();
        let mut shown = Showing::default();
        shown.measures.insert((0, Measure::Bpm), 128.0);
        shown.measures.insert((2, Measure::Bpm), 174.5);
        let mut told = |sb3: &mut Box<dyn Driver>| {
            sent.messages.clear();
            sb3.show(&shown, &mut sent);
            std::mem::take(&mut sent.messages)
        };
        // 12800 is 0x3200, 17450 is 0x442a
        let deck1 = vec![0xf0, 0, 0x20, 0x7f, 0x11, 0, 0, 3, 2, 0, 0, 0xf7];
        let deck2_empty = vec![0xf0, 0, 0x20, 0x7f, 0x12, 0, 0, 0, 0, 0, 0, 0xf7];
        assert_eq!(told(&mut sb3), [deck1.clone(), deck2_empty]);
        assert!(told(&mut sb3).is_empty(), "told once");
        sb3.key(Control::note(2, 0x72), &mut Sent::default());
        assert_eq!(told(&mut sb3), [vec![0xf0, 0, 0x20, 0x7f, 0x13, 0, 0, 4, 4, 2, 0xa, 0xf7]]);
        sb3.key(Control::note(0, 0x72), &mut Sent::default());
        assert_eq!(told(&mut sb3), [deck1], "told again of a deck come back to");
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
    fn the_ddj_1000_shows_a_deck_on_that_decks_own_channel() {
        let mut ddj = driver("Pioneer DDJ-1000").unwrap();
        let mut sent = Sent::default();
        ddj.open(&mut sent);
        assert_eq!(sent.messages[0], [0xf0, 0, 0x40, 5, 0, 0, 2, 0, 0, 3, 1, 0xf7]);
        assert!(sent.messages.contains(&vec![0x93, 0x5d, 0x00]), "deck 4's display shown");
        let mut shown = Showing::default();
        shown.measures.insert((1, Measure::Bpm), 128.06);
        shown.measures.insert((1, Measure::Turn), 2.75);
        shown.measures.insert((1, Measure::Remaining), 754.6);
        ddj.show(&shown, &mut sent);
        let at = |control| sent.lights.iter().rev().find(|(c, _)| *c == control).unwrap().1;
        let wide = |n| (at(Control::control_change(1, n)), at(Control::control_change(1, n + 0x20)));
        assert_eq!((wide(0x15), wide(0x14)), ((10, 1), (2, 14)));
        assert_eq!((at(Control::note(1, 0x42)), at(Control::note(1, 0x43))), (12, 34));
    }

    #[test]
    fn a_model_of_no_driver_has_none() {
        assert!(driver("Pioneer DDJ-400").is_none());
    }
}

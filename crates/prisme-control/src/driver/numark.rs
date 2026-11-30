//! Numark controllers with screens on their jog wheels: what each screen shows, as their
//! scripts send it; beside it, what the model's table sends.

use super::messages;
use super::{models, Driver, Out, Shown, Shows};
use crate::source::Measure;

fn model_of(model: &str) -> Option<&'static Model> {
    match model {
        "Numark Mixtrack Platinum" => Some(&PLATINUM),
        "Numark Mixtrack Platinum FX" => Some(&PLATINUM_FX),
        "Numark NS4FX" => Some(&NS4FX),
        "Numark NS6II" => Some(&NS6II),
        _ => None,
    }
}

pub(super) fn driver(model: &str) -> Option<Box<dyn Driver>> {
    let screens = model_of(model)?;
    let sent = models::family("numark").and_then(|m| m.iter().find(|(name, _)| *name == model));
    Some(Box::new(Screens {
        screens,
        sent: sent.map(|(_, m)| messages::sending(m)),
        shown: Default::default(),
    }))
}

pub(super) fn shows(model: &str) -> Shows {
    let Some(of) = model_of(model) else { return Shows::default() };
    let range = of.tempo_range.then_some(Measure::TempoRange);
    Shows { meters: 0, screens: of.screens.iter().map(|s| s.measure).chain(range).collect() }
}

const DECKS: usize = 4;

/// A number a screen shows: `measure` of the deck times `scale`, plus `offset`, in `nibbles`
/// nibbles from the most significant (two's complement below zero), the first told by the
/// sign (8 at or above zero, 7 below) when `signed`; sent in its screen message number
/// `message`.
struct Screen {
    message: u8,
    measure: Measure,
    scale: f64,
    offset: f64,
    nibbles: u8,
    signed: bool,
}

/// What a model's screens show, and whether a key of each deck shows its tempo range.
struct Model {
    screens: &'static [Screen],
    tempo_range: bool,
}

const fn screen(message: u8, measure: Measure, scale: f64, offset: f64, nibbles: u8, signed: bool) -> Screen {
    Screen { message, measure, scale, offset, nibbles, signed }
}

const BPM: Screen = screen(1, Measure::Bpm, 100.0, 0.0, 6, false);
const TEMPO: Screen = screen(2, Measure::Tempo, 100.0, 0.0, 6, true);
/// The length, the last millisecond before the track's end.
const LENGTH: Screen = screen(3, Measure::Duration, 1000.0, -1.0, 8, true);
const PLAYED: Screen = screen(4, Measure::Elapsed, 1000.0, 0.0, 8, true);

static PLATINUM: Model = Model { screens: &[BPM, LENGTH, PLAYED], tempo_range: false };
static PLATINUM_FX: Model = Model { screens: &[BPM, TEMPO, LENGTH, PLAYED], tempo_range: true };
/// Its tempo from 0x800000 at zero.
static NS4FX: Model = Model {
    screens: &[BPM, screen(2, Measure::Tempo, 100.0, 8_388_608.0, 6, false), LENGTH, PLAYED],
    tempo_range: true,
};
/// Its times in steps of 16 ms, 62.5 a second.
static NS6II: Model = Model {
    screens: &[
        BPM,
        TEMPO,
        screen(3, Measure::Duration, 62.5, 0.0, 7, true),
        screen(4, Measure::Elapsed, 62.5, 0.0, 7, true),
    ],
    tempo_range: true,
};

struct Screens {
    screens: &'static Model,
    /// What its table sends on opening and closing.
    sent: Option<Box<dyn Driver>>,
    /// The numbers each screen of each deck was last sent, and its tempo range.
    shown: [[Option<i64>; 5]; DECKS],
}

impl Screen {
    fn number(&self, value: f64) -> i64 {
        (value * self.scale + self.offset).round() as i64
    }

    /// The message showing `number` on deck `deck`'s screen (0 for deck A).
    fn message(&self, deck: u8, number: i64) -> Vec<u8> {
        let mut message = vec![0xf0, 0x00, 0x20, 0x7f, deck + 1, self.message];
        let first = message.len();
        message.extend((0..self.nibbles).rev().map(|at| ((number >> (4 * u32::from(at))) & 0x0f) as u8));
        if self.signed {
            message[first] = if number < 0 { 0x07 } else { 0x08 };
        }
        message.push(0xf7);
        message
    }
}

impl Driver for Screens {
    fn open(&mut self, out: &mut dyn Out) {
        if let Some(sent) = &mut self.sent {
            sent.open(out);
        }
    }

    fn close(&mut self, out: &mut dyn Out) {
        if let Some(sent) = &mut self.sent {
            sent.close(out);
        }
    }

    fn show(&mut self, shown: &dyn Shown, out: &mut dyn Out) {
        if let Some(sent) = &mut self.sent {
            sent.show(shown, out);
        }
        for deck in 0..DECKS {
            for (at, screen) in self.screens.screens.iter().enumerate() {
                let Some(value) = shown.measure(deck, screen.measure) else { continue };
                let number = screen.number(value);
                if self.shown[deck][at].replace(number) != Some(number) {
                    out.send(&screen.message(deck as u8, number));
                }
            }
            let range = shown.measure(deck, Measure::TempoRange).filter(|_| self.screens.tempo_range);
            if let Some(range) = range.map(|r| r.round().clamp(0.0, 127.0) as i64) {
                if self.shown[deck][4].replace(range) != Some(range) {
                    out.send(&[0x90 | deck as u8, 14, range as u8]);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::driver::testing::{Sent, Showing};

    #[test]
    fn its_screens_show_the_numbers_as_its_script_sends_them() {
        // 128.50 BPM: 12850 = 0x3232, in six nibbles
        assert_eq!(BPM.message(0, 12850), [0xf0, 0, 0x20, 0x7f, 1, 1, 0, 0, 3, 2, 3, 2, 0xf7]);
        // 3 min 20 s less a millisecond: 199999 = 0x30d3f, the sign nibble first
        assert_eq!(LENGTH.message(1, 199_999), [0xf0, 0, 0x20, 0x7f, 2, 3, 8, 0, 0, 3, 0, 0xd, 3, 0xf, 0xf7]);
        assert_eq!(PLAYED.message(3, -1)[6], 0x07);
        assert_eq!(LENGTH.number(200.0), 199_999);
        // the NS4FX's tempo -1.5 %: 0x800000 - 150
        assert_eq!(NS4FX.screens[1].number(-1.5), 0x7f_ff6a);
    }

    #[test]
    fn a_screen_is_sent_again_only_when_its_number_changes() {
        let mut platinum = driver("Numark Mixtrack Platinum FX").unwrap();
        let mut shown = Showing::default();
        shown.measures.insert((0, Measure::Bpm), 128.0);
        shown.measures.insert((0, Measure::TempoRange), 8.0);
        let mut sent = Sent::default();
        platinum.show(&shown, &mut sent);
        platinum.show(&shown, &mut sent);
        let screens = |sent: &Sent| sent.messages.iter().filter(|m| m[0] == 0xf0).count();
        assert_eq!(screens(&sent), 1);
        assert!(sent.messages.contains(&vec![0x90, 14, 8]), "the tempo range");
        shown.measures.insert((0, Measure::Bpm), 128.5);
        platinum.show(&shown, &mut sent);
        assert_eq!(screens(&sent), 2);
    }
}

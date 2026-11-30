//! Native Instruments Traktor Kontrol controllers, over HID.

mod s4_mk3_fields;

use super::{meter_scale, Driver, Hardware, Level, Out, Shown, Shows};
use crate::hid::{Field, HidDevice, Led, OutputReport};
use crate::message::Control;
use std::collections::BTreeMap;

const S4_MK3: &str = "Native Instruments Traktor Kontrol S4 MK3";

pub(super) fn driver(model: &str) -> Option<Box<dyn Driver>> {
    match model {
        S4_MK3 => Some(Box::new(S4Mk3)),
        _ => None,
    }
}

pub(super) fn shows(model: &str) -> Shows {
    match model {
        S4_MK3 => Shows { meters: S4Mk3::DECKS, screens: Vec::new() },
        _ => Shows::default(),
    }
}

pub(super) fn hardware(model: &str) -> Option<Hardware> {
    match model {
        S4_MK3 => Some(S4Mk3::hardware()),
        _ => None,
    }
}

/// Where a field is in its report: `(report, byte, bit, bits)`.
type Place = (u8, u16, u8, u8);

fn field((report, byte, bit, bits): Place) -> Control {
    Control::Hid(Field { report, byte, bit, bits, big_endian: false })
}

/// The S4 MK3: its keys lit by a byte each of output report 128, its four channel meters on
/// output report 129.
struct S4Mk3;

impl S4Mk3 {
    /// The colours its keys show, at full brightness; a dim one is two below.
    const PALETTE: [(&str, u8); 17] = [
        ("#cc0000", 6),
        ("#cc5e00", 10),
        ("#cc7800", 14),
        ("#cc9200", 18),
        ("#cccc00", 22),
        ("#81cc00", 26),
        ("#00cc00", 30),
        ("#00cc49", 34),
        ("#00cccc", 38),
        ("#0091cc", 42),
        ("#0000cc", 46),
        ("#cc00cc", 50),
        ("#ad65ff", 54),
        ("#cc0079", 58),
        ("#cc477e", 62),
        ("#cc4761", 66),
        ("#cccccc", 70),
    ];
    const LIGHTS: u8 = 128;
    const METERS: u8 = 129;
    const DECKS: usize = 4;
    /// A meter's segments below its clip light, and its values: lit, and half lit.
    const SEGMENTS: usize = 13;
    const LIT: u8 = 127;
    const HALF: u8 = 125;

    fn hardware() -> Hardware {
        let fixed = [(51, 6), (52, 30), (53, 46), (54, 22), (55, 14)].into_iter().collect();
        let hid = HidDevice {
            vendor_id: 0x17cc,
            product_id: 0x1720,
            interface: Some(3),
            usage_page: Some(0xff01),
            usage: None,
            inputs: vec![1, 2],
            outputs: vec![
                OutputReport { report: Self::LIGHTS, length: 95, bytes: fixed },
                OutputReport { report: Self::METERS, length: 79, bytes: BTreeMap::new() },
            ],
            rewrite: false,
            leds: s4_mk3_fields::LEDS
                .iter()
                .map(|&(key, byte)| Led { control: field(key), led: Self::light(byte) })
                .collect(),
            brightness: 127,
        };
        let controls = s4_mk3_fields::CONTROLS
            .iter()
            .map(|&(side, name, fields)| (side, name, fields.iter().copied().map(field).collect()))
            .collect();
        let palette = Self::PALETTE.iter().map(|&(colour, value)| (colour.to_owned(), value)).collect();
        Hardware {
            hid: Some(hid),
            controls,
            palette,
            palettes: Vec::new(),
            jog_steps: Some(2880.0),
            deck_light: Some(Self::deck_light),
        }
    }

    /// The colour of each deck at full: red, blue, yellow, purple.
    const DECK_COLOURS: [u8; 4] = [6, 46, 22, 50];

    /// A value written for deck 1's red (6 at full, 4 dim) in the colour of `deck`.
    fn deck_light(deck: u8, value: u8) -> u8 {
        match (value, Self::DECK_COLOURS.get(usize::from(deck).wrapping_sub(1))) {
            (4..=7, Some(colour)) => value + colour - 6,
            _ => value,
        }
    }

    fn light(byte: u16) -> Control {
        field((Self::LIGHTS, byte, 0, 8))
    }

    /// The segment `at` of the meter of deck `deck` (0 for deck A), the last its clip light.
    fn segment(deck: usize, at: usize) -> Control {
        field((Self::METERS, (1 + deck * (Self::SEGMENTS + 2) + at) as u16, 0, 8))
    }
}

impl Driver for S4Mk3 {
    fn open(&mut self, out: &mut dyn Out) {
        // the reports its jog wheels' lights need before they show anything, then its motors
        // at rest
        let mut jogs = [0u8; 27];
        jogs[0] = 0x30;
        jogs[2..4].copy_from_slice(&[1, 3]);
        out.send(&jogs);
        jogs[1] = 1;
        out.send(&jogs);
        out.send(&[0x31, 1, 32, 1, 0, 0, 1, 32, 1, 0, 0]);
    }

    fn close(&mut self, out: &mut dyn Out) {
        let mut lights = vec![0u8; 95];
        lights[0] = Self::LIGHTS;
        out.send(&lights);
        let mut meters = vec![0u8; 79];
        meters[0] = Self::METERS;
        out.send(&meters);
        // the lights around both jog wheels off
        let mut rings = vec![0u8; 41];
        rings[0] = 0x32;
        out.send(&rings);
        rings[1] = 1;
        out.send(&rings);
    }

    /// Each deck's meter as its script lights it: the segments up to the level, the next half lit
    /// past its half, the clip light while the deck clips.
    fn show(&mut self, shown: &dyn Shown, out: &mut dyn Out) {
        for deck in 0..Self::DECKS {
            let level = Level::Deck(deck);
            let scaled = shown.level(level).map_or(0.0, |peak| meter_scale(peak) * Self::SEGMENTS as f32);
            let full = scaled.floor() as usize;
            let half = scaled - full as f32 > 0.5 && full < Self::SEGMENTS;
            for at in 0..=Self::SEGMENTS {
                let value = match at {
                    _ if full > 0 && at <= full => Self::LIT,
                    _ if full > 0 && half && at == full + 1 => Self::HALF,
                    _ => 0,
                };
                out.light(Self::segment(deck, at), value);
            }
            let clip = if shown.clipping(level) { Self::LIT } else { 0 };
            out.light(Self::segment(deck, Self::SEGMENTS + 1), clip);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::driver::testing::{Sent, Showing};

    #[test]
    fn a_meter_lights_its_segments_up_to_the_level_and_the_next_half() {
        let mut s4 = S4Mk3;
        // on the meters' scale, 0.55 of deck B's 13 segments (7.15) and 0.5 of deck C's (6.5)
        let at_scale = |level: f32| (10f32.powf(level) - 1.0) / 9.0;
        let levels = [(1, at_scale(0.55)), (2, at_scale(0.5))].into();
        let shown = Showing { levels, clipping: vec![1], ..Default::default() };
        let mut sent = Sent::default();
        s4.show(&shown, &mut sent);
        let column = |deck| -> Vec<u8> {
            (0..=S4Mk3::SEGMENTS + 1)
                .map(|at| {
                    sent.lights.iter().find(|(c, _)| *c == S4Mk3::segment(deck, at)).map_or(0, |(_, v)| *v)
                })
                .collect()
        };
        let lit = |full: usize, half: bool, clip: bool| -> Vec<u8> {
            let mut values = vec![127; full + 1];
            values.extend(half.then_some(125));
            values.resize(S4Mk3::SEGMENTS + 1, 0);
            values.push(if clip { 127 } else { 0 });
            values
        };
        assert_eq!(column(1), lit(7, false, true));
        assert_eq!(column(2), lit(6, false, false));
        assert_eq!(column(0), vec![0; S4Mk3::SEGMENTS + 2], "a deck at silence");
    }

    #[test]
    fn its_controls_are_named_on_each_side() {
        let hardware = S4Mk3::hardware();
        assert_eq!(hardware.controls("left", "play"), Some(vec![field((1, 5, 0, 1))]));
        assert_eq!(hardware.controls("left", "pads").map(|p| p.len()), Some(8));
        assert!(hardware.controls("right", "play").is_some_and(|p| p != vec![field((1, 5, 0, 1))]));
        assert!(hardware.hid.is_some_and(|h| h.leds.len() > 60));
    }
}

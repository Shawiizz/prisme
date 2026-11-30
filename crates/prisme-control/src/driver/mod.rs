//! The drivers: the code that speaks to a controller beyond notes and controllers lit by their
//! own values. A profile names its driver (`"driver": "pioneer-ddj"`); the driver knows each
//! model of its family by the profile's name, and sends what the model wants when it is opened
//! and closed, and what it shows of the decks at each tick: meters, rings, screens.

mod numark;
mod pioneer;

use crate::message::Control;
use crate::source::Measure;

/// A level a controller shows, the peak of the moment (1 at full scale).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    /// Of a deck, by its place (0 for deck A).
    Deck(usize),
    Main,
    MainLeft,
    MainRight,
}

/// What a driver shows of the application.
pub trait Shown {
    /// A measure of the track of a deck, by its place; `None` while it holds no track.
    fn measure(&self, deck: usize, measure: Measure) -> Option<f64>;
    /// A level of the moment; `None` for a deck the engine does not run.
    fn level(&self, level: Level) -> Option<f32>;
    /// Whether `level` reached full scale a moment ago.
    fn clipping(&self, level: Level) -> bool;
}

/// Where a driver sends.
pub trait Out {
    /// A whole message: MIDI, SysEx, or a HID output report.
    fn send(&mut self, message: &[u8]);
    /// The light of `control` at `value`, sent only when it changed.
    fn light(&mut self, control: Control, value: u8);
}

/// The code of a controller family.
pub trait Driver: Send {
    /// Sent when the controller is opened.
    fn open(&mut self, _out: &mut dyn Out) {}
    /// Sent when it is closed, after its lights went off.
    fn close(&mut self, _out: &mut dyn Out) {}
    /// What it shows at a tick of the clock.
    fn show(&mut self, _shown: &dyn Shown, _out: &mut dyn Out) {}
}

/// The driver `name` for the model `model`; `None` for a driver or a model this Prisme does
/// not have.
pub fn driver(name: &str, model: &str) -> Option<Box<dyn Driver>> {
    match name {
        "numark" => numark::driver(model),
        "pioneer-ddj" => pioneer::driver(model),
        _ => None,
    }
}

/// A level on the scale of the meters of most controllers' own scripts (Mixxx's): the level
/// of the moment, 0 to 1, as its decibels are spread over the meter.
pub fn meter_scale(level: f32) -> f32 {
    (9.0 * level.clamp(0.0, 1.0) + 1.0).log10()
}

/// What a driver sent, and what it is shown, for its tests.
#[cfg(test)]
pub(crate) mod testing {
    use super::{Level, Out, Shown};
    use crate::message::Control;
    use crate::source::Measure;
    use std::collections::HashMap;

    #[derive(Default)]
    pub struct Sent {
        pub messages: Vec<Vec<u8>>,
        pub lights: Vec<(Control, u8)>,
    }

    impl Out for Sent {
        fn send(&mut self, message: &[u8]) {
            self.messages.push(message.to_vec());
        }

        fn light(&mut self, control: Control, value: u8) {
            self.lights.push((control, value));
        }
    }

    #[derive(Default)]
    pub struct Showing {
        pub levels: HashMap<usize, f32>,
        pub clipping: Vec<usize>,
        pub measures: HashMap<(usize, Measure), f64>,
    }

    impl Shown for Showing {
        fn measure(&self, deck: usize, measure: Measure) -> Option<f64> {
            self.measures.get(&(deck, measure)).copied()
        }

        fn level(&self, level: Level) -> Option<f32> {
            match level {
                Level::Deck(deck) => self.levels.get(&deck).copied(),
                _ => None,
            }
        }

        fn clipping(&self, level: Level) -> bool {
            matches!(level, Level::Deck(deck) if self.clipping.contains(&deck))
        }
    }
}

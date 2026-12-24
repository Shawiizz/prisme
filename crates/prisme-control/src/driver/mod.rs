//! The drivers: the code that speaks to a controller beyond notes and controllers lit by their
//! own values. A profile names its driver (`"driver": "pioneer"`); the driver knows each
//! model of its family by the profile's name, and sends what the model wants when it is opened
//! and closed, and what it shows of the decks at each tick: meters, rings, screens.

mod messages;
mod models;
mod native_instruments;
mod numark;
mod pioneer;
mod reports;

use crate::hid::HidDevice;
use crate::message::Control;
use crate::source::Measure;
use std::collections::BTreeMap;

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
    /// A key of the controller was pressed or let go.
    fn key(&mut self, _key: Control, _out: &mut dyn Out) {}
}

/// The driver `name` for the model `model`; `None` for a driver or a model this Prisme does
/// not have.
pub fn driver(name: &str, model: &str) -> Option<Box<dyn Driver>> {
    let own = match name {
        "native-instruments" => native_instruments::driver(model),
        "numark" => numark::driver(model),
        "pioneer" => pioneer::driver(model),
        _ => None,
    };
    own.or_else(|| reports::driver(models::hid_family(name)?, model))
        .or_else(|| messages::driver(models::family(name)?, model))
}

/// What a driver tells of its model before it is opened: its controls by name, how it is
/// found and written to over HID, the values of its lights by colour, its jogs' steps.
#[derive(Debug, Clone, Default)]
pub struct Hardware {
    pub hid: Option<HidDevice>,
    /// Its controls, by side (`""` for none) and name: a row of pads is several.
    pub controls: Vec<(&'static str, &'static str, Vec<Control>)>,
    /// Its lights' values by the colour of their action (a hot cue's), the nearest's.
    pub palette: BTreeMap<String, u8>,
    /// The values of the lights that have their own: each of the three of a light of three
    /// colours, say.
    pub palettes: Vec<(Control, BTreeMap<String, u8>)>,
    pub jog_steps: Option<f64>,
    /// A deck's light of a value written for deck 1 (deck, value): the deck's own colour.
    pub deck_light: Option<fn(u8, u8) -> u8>,
}

impl Hardware {
    /// The values by colour of the light `light`.
    pub fn palette_of(&self, light: Control) -> &BTreeMap<String, u8> {
        self.palettes.iter().find(|(c, _)| *c == light).map_or(&self.palette, |(_, palette)| palette)
    }

    /// The controls of `side` (`""` for none) named `name`.
    pub fn controls(&self, side: &str, name: &str) -> Option<Vec<Control>> {
        self.controls.iter().find(|(s, n, _)| *s == side && *n == name).map(|(_, _, c)| c.clone())
    }
}

/// What the driver `name` tells of the model `model`; `None` for a driver that names no
/// controls of its own (its controllers' are notes and controllers).
pub fn hardware(name: &str, model: &str) -> Option<Hardware> {
    let own = match name {
        "native-instruments" => native_instruments::hardware(model),
        _ => None,
    };
    own.or_else(|| reports::hardware(models::hid_family(name)?, model))
        .or_else(|| messages::hardware(models::family(name)?, model))
}

/// What a driver shows by itself, beside its profile's lights: the decks' meters it lights,
/// the measures its screens show.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Shows {
    pub meters: usize,
    pub screens: Vec<Measure>,
}

/// What the driver `name` shows by itself on the model `model`.
pub fn shows(name: &str, model: &str) -> Shows {
    match name {
        "native-instruments" => native_instruments::shows(model),
        "numark" => numark::shows(model),
        "pioneer" => pioneer::shows(model),
        _ => Shows::default(),
    }
}

pub use crate::model::meter_scale;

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

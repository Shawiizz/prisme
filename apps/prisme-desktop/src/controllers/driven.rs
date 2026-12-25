//! What a controller's driver is given: the measures of the decks and the levels of the
//! moment to show, and the controller's lights and messages to show them on.

use super::{Connection, Levels, Link, Lit, Shade};
use prisme_actions::perform::ClipHold;
use prisme_actions::position::output;
use prisme_actions::view::View;
use prisme_control::driver::{self, Driver, Level, Out, Shown};
use prisme_control::{Control, Measure, Model, Source, Wires, MAX_DECKS};
use std::sync::Arc;

/// The levels a driver may show.
const LEVELS: usize = MAX_DECKS + 3;

/// Which levels reached full scale a moment ago.
#[derive(Debug, Default)]
pub(super) struct LevelClips {
    holds: [ClipHold; LEVELS],
    clipping: [bool; LEVELS],
}

fn place(level: Level) -> usize {
    match level {
        Level::Deck(deck) => deck,
        Level::Main => MAX_DECKS,
        Level::MainLeft => MAX_DECKS + 1,
        Level::MainRight => MAX_DECKS + 2,
    }
}

fn all_levels() -> impl Iterator<Item = Level> {
    (0..MAX_DECKS).map(Level::Deck).chain([Level::Main, Level::MainLeft, Level::MainRight])
}

impl LevelClips {
    fn heard(&mut self, levels: &Levels, now_s: f64) {
        for level in all_levels() {
            if let Some(peak) = levels.level(level) {
                self.clipping[place(level)] = self.holds[place(level)].heard(peak, now_s);
            }
        }
    }
}

/// What a driver shows: `view`, and the levels last measured, of what its controller is wired to.
struct Showing<'s> {
    view: &'s View,
    levels: Option<&'s (Levels, LevelClips)>,
    wires: Wires,
}

impl Showing<'_> {
    /// The level the controller's own `level` is.
    fn wired(&self, level: Level) -> Option<Level> {
        match level {
            Level::Deck(own) => self.wires.deck(own).map(Level::Deck),
            main => self.wires.mixer.then_some(main),
        }
    }
}

impl Shown for Showing<'_> {
    fn measure(&self, deck: usize, measure: Measure) -> Option<f64> {
        output(&Source::Measured(self.wires.deck(deck)?, measure), self.view)
    }

    fn level(&self, level: Level) -> Option<f32> {
        self.levels.and_then(|(levels, _)| levels.level(self.wired(level)?))
    }

    fn clipping(&self, level: Level) -> bool {
        let level = self.wired(level);
        level.zip(self.levels).is_some_and(|(level, (_, clips))| clips.clipping[place(level)])
    }
}

/// Where a driver sends: the controller's link, its lights sent only when they change.
struct Sending<'s> {
    lit: &'s mut Lit,
    link: &'s mut Link,
}

impl Out for Sending<'_> {
    fn send(&mut self, message: &[u8]) {
        self.link.send(message);
    }

    fn light(&mut self, control: Control, value: u8) {
        if let Some(lighting) = self.lit.light(control, Shade::Steady(value)) {
            self.link.apply(lighting);
        }
    }
}

/// The driver `profile` names, for its model.
pub(super) fn driver_of(profile: Option<&Model>) -> Option<Box<dyn Driver>> {
    let profile = profile?;
    driver::driver(profile.driver.as_deref()?, &profile.name)
}

impl Connection {
    /// Driven by `profile` from now on, wired as `wires` say, and by its driver: a driver of another
    /// model starts anew.
    pub(super) fn set_profile(&mut self, profile: Option<Arc<Model>>, wires: Wires) {
        let model = |p: &Option<Arc<Model>>| p.as_ref().map(|p| (p.driver.clone(), p.name.clone()));
        if model(&self.profile) != model(&profile) {
            self.driver = driver_of(profile.as_deref());
        }
        (self.profile, self.wires) = (profile, wires);
    }

    /// Its driver, if it has one, given its lights and its messages.
    pub(super) fn drive(&mut self, act: impl FnOnce(&mut dyn Driver, &mut dyn Out)) {
        let Connection { driver, lit, link, .. } = self;
        if let Some(driver) = driver {
            act(driver.as_mut(), &mut Sending { lit, link });
        }
    }

    /// The levels its driver shows from now on, heard at `now_s`.
    pub(super) fn heard(&mut self, levels: &Levels, now_s: f64) {
        if self.driver.is_none() {
            return;
        }
        let (kept, clips) = self.levels.get_or_insert_with(|| (*levels, LevelClips::default()));
        *kept = *levels;
        clips.heard(levels, now_s);
    }

    /// What its driver shows of `view` and of the levels last heard.
    pub(super) fn show_driven(&mut self, view: &View) {
        let Connection { driver, lit, link, levels, wires, .. } = self;
        if let Some(driver) = driver {
            let shown = Showing { view, levels: levels.as_ref(), wires: *wires };
            driver.show(&shown, &mut Sending { lit, link });
        }
    }
}

impl Levels {
    /// The level of the moment of `level`: of a deck the engine runs, or of the main output.
    pub(super) fn level(&self, level: Level) -> Option<f32> {
        match level {
            Level::Deck(deck) => (deck < self.deck_count).then(|| self.decks[deck]),
            Level::Main => Some(self.main),
            Level::MainLeft => Some(self.sides[0]),
            Level::MainRight => Some(self.sides[1]),
        }
    }
}

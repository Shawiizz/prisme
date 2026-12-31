//! Where the faders, the knobs and the switches of the controllers stand. A controller may tell it
//! once, as it is plugged in, whatever it drives by then: it is kept, and each setting goes there
//! as soon as it can.

use super::Controllers;
use crate::actions::{Actions, Gesture, Host, Moved, Source};
use crate::state::lock;
use prisme_actions::available::available;
use prisme_actions::input::{stays, Input};
use prisme_actions::position::position;
use prisme_actions::screen::{shares_tempo, tempo_moved, TempoMoved};
use prisme_actions::view::View;
use prisme_control::{DeckAction, Target, MAX_DECKS};
use tracing::info;

impl Controllers {
    /// The settings that wait to go where the controllers' controls stand go there, those that can
    /// as `view` shows the application: the controller told it before it was cabled, before Prisme
    /// mixed or while the audience heard them.
    pub fn catch_up(&self, host: &impl Host, view: &View) {
        let behind: Vec<(String, Vec<(Target, f32)>)> = lock(&self.connections)
            .iter()
            .filter_map(|c| {
                let waits = |target: &Target| {
                    stays(target)
                        && available(view, target)
                        && !view.hears(target)
                        && host.actions().waits(&c.device, target)
                };
                let (reader, mappings) = (lock(&self.reader), lock(&self.mappings));
                let settings = reader.standing(&mappings, &c.device, &c.wires, waits);
                (!settings.is_empty()).then(|| (c.device.clone(), settings))
            })
            .collect();
        for (device, settings) in behind {
            info!("controller {device}: {} settings go where its controls stand", settings.len());
            let jog_steps_per_turn = self.jog_steps_per_turn(&device);
            let moved = Moved { device: device.as_str().into(), at_s: 0.0, jog_steps_per_turn };
            let gesture = Gesture::new();
            for (target, at) in settings {
                host.actions().put(&device, &target, at);
                host.perform(&target, Input::Stands(at), Source::Controller(moved.clone()), gesture);
            }
        }
    }

    /// Where the controllers' tempo faders stand, of the decks whose tempo none drives until it is
    /// brought there: moved on the screen, or of another range since.
    pub fn tempo_faders_apart(&self, actions: &Actions, view: &View) -> [Option<f32>; MAX_DECKS] {
        // of decks in sync, each fader moves the tempo from where it is
        let alone = |deck| {
            deck < view.decks_in_use
                && tempo_moved(view, deck) == TempoMoved::Own
                && !shares_tempo(view, deck)
        };
        let is_tempo =
            |target: &Target| matches!(*target, Target::Deck(deck, DeckAction::Pitch) if alone(deck));
        let mut apart = [None; MAX_DECKS];
        let mut driven = [false; MAX_DECKS];
        for c in lock(&self.connections).iter() {
            let (reader, mappings) = (lock(&self.reader), lock(&self.mappings));
            for (target, place) in reader.standing_now(&mappings, &c.device, &c.wires, is_tempo) {
                let (Some(deck), Some(at)) = (target.deck(), position(&target, view)) else { continue };
                if actions.apart(&c.device, &target, place, at) {
                    apart[deck] = Some(place);
                } else {
                    driven[deck] = true;
                }
            }
        }
        std::array::from_fn(|deck| apart[deck].filter(|_| !driven[deck]))
    }
}

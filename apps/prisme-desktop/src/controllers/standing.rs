//! Where the faders, the knobs and the switches of the controllers stand. A controller may tell it
//! once, as it is plugged in, whatever it drives by then: it is kept, and each setting goes there
//! as soon as it can.

use super::Controllers;
use crate::actions::{Gesture, Host, Moved, Source};
use crate::state::lock;
use prisme_actions::available::available;
use prisme_actions::input::{stays, Input};
use prisme_actions::view::View;
use prisme_control::Target;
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
}

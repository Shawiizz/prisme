//! The cables a controller usually has, read from what it is: each of its decks to one of
//! Prisme's, its faders and its keys to the mixer and, where Prisme mixes for it, the master and
//! the headphones to its card. Only what nothing there has yet is given: no cable is moved, and
//! the sound stays where it is. They are laid by themselves once, when the controller is met.

use crate::device::{Access, Controller, Device, DeviceKey, Side};
use crate::ports::{Cable, ControlPart, Sink, Source, Span};
use crate::rig::Rig;
use serde::{Deserialize, Serialize};
use std::cmp::Reverse;
use std::collections::BTreeSet;

/// What was met of the controllers, whose usual cables are not laid by themselves again: their
/// controls and their cards, either of which the system may show a while after the other.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(rename = "ControllersMet"))]
pub struct Met {
    pub(crate) controls: BTreeSet<DeviceKey>,
    pub(crate) cards: BTreeSet<DeviceKey>,
}

impl Met {
    /// `key`, a controller or its card, is new again.
    pub(crate) fn forget(&mut self, key: &DeviceKey) {
        self.controls.remove(key);
        self.cards.remove(key);
    }
}

/// The cables a controller was given.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(rename = "ControllerCabled"))]
pub struct Cabled {
    pub model: String,
    pub cables: Vec<Cable>,
}

/// The controller of `device`, if Prisme knows what it is made of.
fn known_controller(device: &Device) -> Option<&Controller> {
    device.controller.as_ref().filter(|c| c.taught.is_none())
}

/// The controllers among `devices` that can be met: known, and not turned off by the DJ.
fn to_meet(devices: &[Device]) -> impl Iterator<Item = (&Device, &Controller)> {
    let on = |c: &&Controller| c.access != Access::Off;
    devices.iter().filter_map(move |device| Some((device, known_controller(device).filter(on)?)))
}

/// Whether the controller `cable` comes from is among `devices` and on, or the card it is on.
fn is_there(cable: &Cable, devices: &[Device]) -> bool {
    let acts = |c: &Controller| c.port.is_some() && c.access != Access::Off;
    devices.iter().any(|device| match cable.controller() {
        Some(key) => device.controller.as_ref().is_some_and(|c| c.key == *key && acts(c)),
        None => cable.device() == Some(&device.key) && !device.drivers.is_empty(),
    })
}

impl Rig {
    /// The usual cables the controller of `device`, one of `devices`, can still be given, with
    /// `decks` decks in use.
    pub fn usual_cables(&self, device: &Device, devices: &[Device], decks: usize) -> Vec<Cable> {
        let Some(controller) = known_controller(device) else { return Vec::new() };
        let mut cables = self.usual_controls(controller, devices, decks);
        cables.extend(self.usual_sound(device, controller, devices));
        cables
    }

    /// Whether a controller among `devices`, or its card, is there for the first time.
    pub fn meets(&self, devices: &[Device]) -> bool {
        to_meet(devices).any(|(device, controller)| {
            controller.port.is_some() && !self.met.controls.contains(&controller.key)
                || !device.drivers.is_empty() && !self.met.cards.contains(&device.key)
        })
    }

    /// Lays the usual cables of the controllers met for the first time among `devices`, those that
    /// play the sound first, and gives them back. What the DJ has cabled already is left as it is.
    pub fn cable_those_met(&mut self, devices: &[Device], decks: usize) -> Vec<Cabled> {
        let mut met: Vec<_> = to_meet(devices).collect();
        let plays = |device: &Device, c: &Controller| !self.usual_sound(device, c, devices).is_empty();
        met.sort_by_key(|(device, c)| Reverse((plays(device, c), c.decks.len())));
        let mut cabled = Vec::new();
        for (device, controller) in met {
            let new_controls = controller.port.is_some()
                && self.met.controls.insert(controller.key.clone())
                && !self.drives(&controller.key);
            let new_card = !device.drivers.is_empty()
                && self.met.cards.insert(device.key.clone())
                && !self.sounds(&device.key);
            let mut cables = Vec::new();
            if new_controls {
                cables.extend(self.usual_controls(controller, devices, decks));
            }
            if new_card {
                cables.extend(self.usual_sound(device, controller, devices));
            }
            if !cables.is_empty() {
                self.cables.extend(cables.iter().cloned());
                cabled.push(Cabled { model: controller.model.clone(), cables });
            }
        }
        cabled
    }

    /// Each deck of `controller` to that of the same place if no controller there drives it, in use
    /// or not, else to the first in use left alone; the rest to the mixer, unless one is there.
    fn usual_controls(&self, controller: &Controller, devices: &[Device], decks: usize) -> Vec<Cable> {
        let there: Vec<&Cable> =
            self.cables.iter().filter(|c| c.controller().is_some() && is_there(c, devices)).collect();
        let mut driven: Vec<u8> = Vec::new();
        for cable in &there {
            if let Sink::Deck { deck } = cable.to {
                driven.push(deck);
            }
        }
        let from = |part| Source::Control { controller: controller.key.clone(), part };
        let laid = |from: &Source| self.cables.iter().any(|c| c.from == *from);
        let mut cables = Vec::new();
        for &own in &controller.decks {
            let from = from(ControlPart::Deck { deck: own });
            let free = |deck: &u8| !driven.contains(deck);
            let deck = Some(own).filter(free).or_else(|| (0..decks as u8).find(free));
            if let Some(deck) = deck.filter(|_| !laid(&from)) {
                driven.push(deck);
                cables.push(Cable { from, to: Sink::Deck { deck } });
            }
        }
        let mixer = Cable { from: from(ControlPart::Mixer), to: Sink::Mixer };
        if controller.mixer && !laid(&mixer.from) && there.iter().all(|c| c.to != Sink::Mixer) {
            cables.push(mixer);
        }
        cables
    }

    /// The master to the first outputs of `device`, where a controller has its speakers, if nothing
    /// there plays it; the headphones to the next if they are nowhere there. Neither if the DJ's own
    /// mixer mixes.
    fn usual_sound(&self, device: &Device, controller: &Controller, devices: &[Device]) -> Vec<Cable> {
        let Some(driver) = device.driver(self.setup_of(&device.key).driver) else { return Vec::new() };
        let played = self.cables.iter().filter(|c| matches!(c.to, Sink::Output { .. }));
        let apart = played.clone().any(|c| matches!(c.from, Source::Deck { .. }));
        let there = |of: fn(&Source) -> bool| played.clone().any(|c| of(&c.from) && is_there(c, devices));
        let master = there(|from| matches!(from, Source::Master | Source::Booth));
        let headphones = there(|from| *from == Source::Headphones);
        let usual = [
            (Source::Master, Span::pair(0), !apart && !master),
            (Source::Headphones, Span::pair(1), !headphones && (!apart || master)),
        ];
        usual
            .into_iter()
            .filter(|(_, span, free)| {
                controller.mixes_in_software && *free && driver.stream_at(Side::Outputs, *span).is_some()
            })
            .map(|(from, span, _)| Cable { from, to: Sink::Output { device: device.key.clone(), span } })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device::testing::{card, controller};

    fn out(device: &str, pair: u16) -> Sink {
        Sink::Output { device: DeviceKey::new(device), span: Span::pair(pair) }
    }

    fn part(name: &str, part: ControlPart) -> Source {
        Source::Control { controller: DeviceKey::new(name), part }
    }

    /// Where each cable of `rig` goes, a word each.
    fn drawn(cables: &[Cable]) -> Vec<String> {
        let words = |cable: &Cable| {
            let from = match &cable.from {
                Source::Control { controller, part: ControlPart::Deck { deck } } => {
                    format!("{controller}.{deck}")
                }
                Source::Control { controller, part: ControlPart::Mixer } => format!("{controller}.mixer"),
                from => format!("{from:?}"),
            };
            match &cable.to {
                Sink::Deck { deck } => format!("{from}>{}", char::from(b'A' + deck)),
                Sink::Output { device, span } => format!("{from}>{device}:{}", span.first + 1),
                to => format!("{from}>{to:?}"),
            }
        };
        cables.iter().map(words).collect()
    }

    fn laid(cabled: &[Cabled]) -> Vec<String> {
        cabled.iter().flat_map(|c| drawn(&c.cables)).collect()
    }

    fn with_decks(mut device: Device, decks: &[u8]) -> Device {
        device.controller.as_mut().unwrap().decks = decks.to_vec();
        device
    }

    const FLX4: [&str; 5] =
        ["flx4.0>A", "flx4.1>B", "flx4.mixer>Mixer", "Master>flx4:1", "Headphones>flx4:3"];

    #[test]
    fn a_controller_is_cabled_once_as_it_is_met_and_never_again_by_itself() {
        let mut rig = Rig::default();
        let there = [card("umc", 4, 4), controller("flx4", 4)];
        assert_eq!(laid(&rig.cable_those_met(&there, 2)), FLX4);
        assert!(rig.cable_those_met(&there, 2).is_empty());
        rig.cables.clear();
        assert!(!rig.meets(&there) && rig.cable_those_met(&there, 2).is_empty(), "cut by the DJ");
        assert_eq!(drawn(&rig.usual_cables(&there[1], &there, 2)), FLX4, "for the DJ to ask for");
        rig.forget(&DeviceKey::new("flx4"));
        assert_eq!(laid(&rig.cable_those_met(&there, 2)), FLX4, "forgotten, it is new again");
    }

    #[test]
    fn its_card_and_its_controls_are_cabled_as_each_comes() {
        let whole = || controller("flx4", 4);
        let mut without_card = whole();
        without_card.drivers.clear();
        let mut without_controls = whole();
        without_controls.controller.as_mut().unwrap().port = None;
        for (first, laid_first) in [(without_card, &FLX4[..3]), (without_controls, &FLX4[3..])] {
            let mut rig = Rig::default();
            assert_eq!(laid(&rig.cable_those_met(&[first], 2)), laid_first);
            rig.cable_those_met(&[whole()], 2);
            assert_eq!(rig.cables.len(), FLX4.len());
        }
    }

    #[test]
    fn what_the_dj_cabled_before_is_left_alone() {
        let mut rig = Rig::default();
        rig.connect(Source::Master, out("flx4", 0), 2).unwrap();
        let there = [controller("flx4", 4)];
        assert_eq!(laid(&rig.cable_those_met(&there, 2)), FLX4[..3], "its controls alone were not");
        assert_eq!(drawn(&rig.usual_cables(&there[0], &there, 2)), FLX4[4..]);
    }

    #[test]
    fn one_turned_off_is_not_met() {
        let mut rig = Rig::default();
        let mut off = controller("flx4", 4);
        off.controller.as_mut().unwrap().access = Access::Off;
        assert!(!rig.meets(std::slice::from_ref(&off)));
        assert!(rig.cable_those_met(&[off], 2).is_empty());
        assert!(rig.meets(&[controller("flx4", 4)]));
    }

    #[test]
    fn the_sound_stays_where_it_is() {
        let headphones = |cables: &[(Source, Sink)]| {
            let mut rig = Rig::default();
            for (from, to) in cables {
                rig.connect(from.clone(), to.clone(), 2).unwrap();
            }
            let there = [card("umc", 4, 4), controller("flx4", 4)];
            let laid = laid(&rig.cable_those_met(&there, 2));
            assert_eq!(laid[..3], FLX4[..3]);
            laid[3..].to_vec()
        };
        let master = || (Source::Master, out("umc", 0));
        assert_eq!(headphones(&[master()]), [FLX4[4]], "its headphones only");
        assert!(headphones(&[master(), (Source::Headphones, out("umc", 1))]).is_empty());
        assert!(
            headphones(&[(Source::Deck { deck: 0 }, out("umc", 0))]).is_empty(),
            "the DJ's mixer has them"
        );
    }

    #[test]
    fn one_that_takes_the_place_of_another_gets_all_its_cables() {
        let mut rig = Rig::default();
        rig.cable_those_met(&[controller("sb2", 4)], 2);
        let there = [controller("flx4", 4)];
        assert_eq!(laid(&rig.cable_those_met(&there, 2)), FLX4, "the other away holds nothing back");
        assert_eq!(rig.cables.len(), 2 * FLX4.len(), "and keeps its own");
        assert!(rig.usual_cables(&there[0], &there, 2).is_empty());
    }

    #[test]
    fn a_mixer_of_the_djs_keeps_the_sound_even_with_its_card_away() {
        let mut rig = Rig::default();
        rig.connect(Source::Deck { deck: 0 }, out("umc", 0), 2).unwrap();
        assert_eq!(laid(&rig.cable_those_met(&[controller("flx4", 4)], 2)), FLX4[..3]);
    }

    #[test]
    fn a_second_controller_takes_the_decks_left_and_no_mixer() {
        let mut rig = Rig::default();
        let there = [with_decks(controller("sb2", 4), &[0, 1]), controller("flx4", 4)];
        rig.cable_those_met(&there[1..], 4);
        assert_eq!(laid(&rig.cable_those_met(&there, 4)), ["sb2.0>C", "sb2.1>D"]);
        let mut two_decks = Rig::default();
        two_decks.cable_those_met(&there[1..], 2);
        assert!(two_decks.cable_those_met(&there, 2).is_empty(), "none is left");
    }

    #[test]
    fn the_third_and_fourth_decks_of_a_controller_wait_for_those_of_prisme() {
        let mut rig = Rig::default();
        let flx10 = with_decks(controller("flx10", 4), &[0, 1, 2, 3]);
        rig.cable_those_met(&[flx10], 2);
        assert_eq!(drawn(&rig.cables)[..4], ["flx10.0>A", "flx10.1>B", "flx10.2>C", "flx10.3>D"]);
    }

    #[test]
    fn the_controller_that_plays_the_sound_comes_first() {
        let mut rig = Rig::default();
        let mut pads = with_decks(controller("pads", 4), &[0, 1]);
        pads.controller.as_mut().unwrap().mixes_in_software = false;
        let cabled = rig.cable_those_met(&[pads, controller("flx4", 4)], 2);
        assert_eq!(laid(&cabled), FLX4);
        assert_eq!(cabled.len(), 1);
        assert!(rig.cables.iter().all(|c| c.from != part("pads", ControlPart::Mixer)));
    }

    #[test]
    fn a_controller_prisme_does_not_know_is_left_to_the_dj() {
        let mut rig = Rig::default();
        let mut unknown = controller("grid", 0);
        unknown.controller.as_mut().unwrap().taught = Some(3);
        assert!(rig.usual_cables(&unknown, std::slice::from_ref(&unknown), 2).is_empty());
        assert!(rig.cable_those_met(&[unknown], 2).is_empty());
    }
}

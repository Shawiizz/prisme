//! The connections: the devices there are, the rig the DJ keeps of them, and the schematic the
//! page draws. Nothing is cabled by itself but a controller, once, the first time it is there.

pub mod audio;
pub mod discovery;
pub mod matching;
pub mod view;

use crate::dto::SchematicDto;
use crate::state::{lock, AppState, Section};
use discovery::Plugged;
use prisme_audio_io::{system_devices, Present};
use prisme_rig::{Device, Problem, Rig};
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

/// What is plugged in is looked at again after this: the system takes a while to tell it, and one
/// change of the rig asks it several times.
const LOOKED_FOR: Duration = Duration::from_millis(500);

/// A device the system tells of and that could not be read is read again, that many looks at most: one
/// being opened may refuse a moment.
const READ_AGAIN: u32 = 5;

/// The devices listed, what they were listed on, and when that was last looked at.
#[derive(Default)]
pub struct Listed {
    seen: Option<Seen>,
    looked: Option<Instant>,
    devices: Vec<Device>,
    /// One the system tells of could not be read.
    unread: bool,
    /// How many more looks read it again.
    again: u32,
    /// The devices are those of a test, whatever is plugged into the computer.
    #[cfg(test)]
    stand_in: bool,
}

/// What the devices are listed on.
#[derive(Clone, PartialEq)]
struct Seen {
    present: Vec<Present>,
    controllers: Vec<Plugged>,
    rig: Rig,
}

impl Listed {
    /// Lists the devices again if what is there is no more what they were listed on, or if one could
    /// not be read: whether they changed. `discover` lists them, `true` to read every one again, and
    /// tells whether each was read.
    fn look(&mut self, now: Seen, discover: impl FnOnce(bool) -> (Vec<Device>, bool)) -> bool {
        let seen = self.seen.as_ref();
        let came_or_went = seen.is_none_or(|s| s.present != now.present || s.controllers != now.controllers);
        if came_or_went {
            self.again = READ_AGAIN;
        }
        let read_again = !came_or_went && self.unread && self.again > 0;
        if read_again {
            self.again -= 1;
        }
        if !came_or_went && !read_again && seen.is_some_and(|s| s.rig.setups == now.rig.setups) {
            return false;
        }
        let (devices, whole) = discover(came_or_went || read_again);
        self.unread = !whole;
        self.seen = Some(now);
        let changed = self.devices != devices;
        self.devices = devices;
        changed
    }
}

#[cfg(test)]
impl Listed {
    pub fn stand_in(&mut self, devices: Vec<Device>) {
        self.devices = devices;
        self.stand_in = true;
    }
}

impl AppState {
    pub fn rig(&self) -> Rig {
        self.preferences.read(|p| p.wiring.clone())
    }

    /// The devices plugged in now, listed again if one came or went, or the DJ chose another
    /// driver of one: the page is told if they changed.
    pub fn rig_devices(&self) -> Vec<Device> {
        #[cfg(test)]
        if lock(&self.rig_listed).stand_in {
            return lock(&self.rig_listed).devices.clone();
        }
        let controllers = lock(&self.rig_controllers).clone();
        let rig = self.rig();
        let mut listed = lock(&self.rig_listed);
        let looked = listed.looked.is_some_and(|at| at.elapsed() < LOOKED_FOR);
        if let (Some(seen), true) = (&listed.seen, looked) {
            if seen.controllers == controllers && seen.rig.setups == rig.setups {
                return listed.devices.clone();
            }
        }
        let present = match &listed.seen {
            Some(seen) if looked => seen.present.clone(),
            _ => {
                listed.looked = Some(Instant::now());
                system_devices()
            }
        };
        let plugged = controllers.clone();
        let now = Seen { present: present.clone(), controllers, rig: rig.clone() };
        let changed = listed.look(now, |anew| {
            if anew {
                discovery::forget_listed();
            }
            (discovery::discover(&plugged, &rig), discovery::read_all(&present))
        });
        let devices = listed.devices.clone();
        drop(listed);
        if changed {
            self.moved(Section::Rig);
        }
        devices
    }

    /// The devices as they were last listed: what came or went since is looked for every other second
    /// (see `audio_watchdog`).
    pub fn rig_devices_known(&self) -> Vec<Device> {
        let known = |listed: &Listed| listed.seen.is_some().then(|| listed.devices.clone());
        let devices = known(&lock(&self.rig_listed));
        devices.unwrap_or_else(|| self.rig_devices())
    }

    /// Lists the devices again at the next look.
    pub fn rig_forget_devices(&self) {
        lock(&self.rig_listed).seen = None;
    }

    /// Changes the rig: kept, and told to the page.
    pub fn edit_rig<R>(&self, edit: impl FnOnce(&mut Rig) -> R) -> R {
        let devices = self.rig_devices();
        let mut result = None;
        self.update_preferences(|p| {
            p.wiring.observe(&devices);
            result = Some(edit(&mut p.wiring));
        });
        self.moved(Section::Rig);
        result.expect("the rig was edited")
    }

    /// Looks at the devices again once some came or went.
    pub fn rig_devices_changed(&self) {
        *lock(&self.refused) = None;
        self.rig_forget_devices();
        let devices = self.rig_devices();
        self.update_preferences(|p| p.wiring.observe(&devices));
        self.moved(Section::Rig);
    }

    /// Gives the controllers met for the first time their usual cables, to be told to the DJ:
    /// whether any was given some.
    pub fn cable_those_met(&self) -> bool {
        let (devices, decks) = (self.rig_devices(), self.decks_in_use());
        if !self.rig().meets(&devices) {
            return false;
        }
        let cabled = self.edit_rig(|rig| rig.cable_those_met(&devices, decks));
        let some = !cabled.is_empty();
        lock(&self.cabled).extend(cabled);
        some
    }

    /// The schematic of the connections. Nothing is said to be away until the controllers were looked
    /// for, as Prisme starts.
    pub fn schematic(&self) -> SchematicDto {
        let mut plan = self.rig_plan();
        if !self.rig_looked.load(Ordering::Relaxed) {
            plan.problems.retain(|p| !matches!(p, Problem::Absent { .. }));
        }
        view::schematic(&self.rig(), &self.rig_devices(), &plan)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use prisme_audio_io::{Card, DeviceKind, DeviceRef};
    use prisme_rig::testing::{card, controller};
    use prisme_rig::{DeviceKey, Sink, Source, Span};
    use prisme_session::JsonFile;

    fn rigged(devices: Vec<Device>, to: &str) -> AppState {
        let state = AppState::new(JsonFile::in_memory(Default::default()));
        lock(&state.rig_listed).stand_in(devices);
        let output = Sink::Output { device: DeviceKey::new(to), span: Span::pair(0) };
        state.edit_rig(|rig| rig.connect(Source::Master, output, 2)).unwrap();
        state
    }

    #[test]
    fn a_controller_is_cabled_as_it_is_met_and_told_once() {
        let state = AppState::new(JsonFile::in_memory(Default::default()));
        lock(&state.rig_listed).stand_in(vec![card("umc", 4, 4), controller("flx4", 4)]);
        let before = state.revision();
        assert!(state.cable_those_met());
        assert_eq!(state.rig().cables.len(), 5);
        assert!(state.moved_since(before).contains(&Section::Rig), "the page shows them");
        assert_eq!(lock(&state.cabled).len(), 1);
        let after = state.revision();
        state.edit_rig(|rig| rig.cables.clear());
        assert!(!state.cable_those_met(), "cut by the DJ, nothing comes back");
        assert!(state.moved_since(after).contains(&Section::Rig));
        let looked = state.revision();
        assert!(!state.cable_those_met());
        assert_eq!(state.moved_since(looked), [], "nothing is written for a look");
    }

    fn seen(cards: &[&str]) -> Seen {
        let device = |name: &str| DeviceRef { id: name.into(), name: name.into() };
        let present = cards.iter().map(|name| Present {
            device: device(name),
            kind: DeviceKind::Output,
            card: Card { id: name.to_string(), name: name.to_string(), kind: Default::default() },
        });
        Seen { present: present.collect(), controllers: Vec::new(), rig: Rig::default() }
    }

    #[test]
    fn a_card_that_could_not_be_read_is_read_again_and_told() {
        let mut listed = Listed::default();
        let (there, speakers, flx4) = (["speakers", "flx4"], card("speakers", 2, 0), card("flx4", 4, 2));
        assert!(listed.look(seen(&there), |_| (vec![speakers.clone()], false)));
        let whole = vec![flx4, speakers];
        let read = listed.look(seen(&there), |anew| {
            assert!(anew, "not as it was listed a moment ago");
            (whole.clone(), true)
        });
        assert!(read && listed.devices == whole);
        assert!(!listed.look(seen(&there), |_| panic!("all were read")));
        assert!(listed.look(seen(&["speakers"]), |_| (vec![whole[1].clone()], true)), "unplugged");
    }

    #[test]
    fn a_card_that_never_lets_itself_be_read_is_let_alone() {
        let mut listed = Listed::default();
        let mut reads = 0;
        for _ in 0..20 {
            listed.look(seen(&["dead"]), |_| {
                reads += 1;
                (Vec::new(), false)
            });
        }
        assert_eq!(reads, 1 + READ_AGAIN);
    }

    #[test]
    fn nothing_is_said_to_be_away_before_the_controllers_are_looked_for() {
        let state = rigged(vec![card("speakers", 2, 0)], "umc");
        state.rig_looked.store(false, Ordering::Relaxed);
        assert!(state.schematic().problems.is_empty());
        state.rig_looked.store(true, Ordering::Relaxed);
        assert_eq!(state.schematic().problems.len(), 1);
    }

    #[test]
    fn the_cables_are_the_same_once_a_device_is_back() {
        let state = rigged(vec![card("umc", 4, 4)], "umc");
        let before = state.rig_plan();
        lock(&state.rig_listed).stand_in(vec![card("speakers", 2, 0)]);
        state.rig_devices_changed();
        let away = state.rig_plan();
        assert!(away.outputs.is_empty() && away.missing.as_deref() == Some("umc"), "it plays nowhere else");
        lock(&state.rig_listed).stand_in(vec![card("speakers", 2, 0), card("umc", 4, 4)]);
        state.rig_devices_changed();
        assert_eq!(state.rig_plan(), before);
    }
}

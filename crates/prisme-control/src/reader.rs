//! What the controllers' events are read as: the layer and the modes they are read in, a
//! 14-bit value's halves, an encoder's steps, a key held, by controller.

use crate::mapping::{Encoding, Mapping, Mappings, Modes, ProfileControl, Shifts};
use crate::message::{Control, Event};
use crate::target::Target;
use crate::wires::Wires;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::LazyLock;

/// What an encoder's steps add up to short of a whole step, carried on to its next.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct StepCarry(f32);

impl StepCarry {
    /// The whole steps of `steps` and what was carried, what falls short of one carried on.
    pub fn whole(&mut self, steps: f32) -> i32 {
        let total = self.0 + steps;
        let whole = total.trunc();
        self.0 = total - whole;
        whole as i32
    }
}

/// Turns events into values, controller by controller.
#[derive(Debug, Default)]
pub struct Reader {
    devices: HashMap<String, DeviceReader>,
}

/// What is read of a controller: the high half of its 14-bit controls until their low half
/// comes, whether its shift is held, the mode of each group of its controls, and the layer
/// and modes each key held down was pressed in (its release ends that press, wherever shift
/// and the modes are by then).
#[derive(Debug, Default)]
struct DeviceReader {
    /// What each control last sent, whatever it drove then: where the faders, the knobs and the
    /// switches stand.
    told: HashMap<Control, u16>,
    /// The controls that last told the value they had told before.
    still: HashSet<Control>,
    coarse: HashMap<Control, u16>,
    shifts: Shifts,
    /// The shift key held with an action for being let go alone, while no other control moved
    /// since it was pressed.
    alone: Option<Control>,
    modes: Modes,
    /// The modes its groups begin in.
    first_modes: Modes,
    /// How many times a shift or a mode key changed the layer read.
    layer_changes: u32,
    pressed: HashMap<Control, (Shifts, Modes)>,
    /// The mode each group held in a mode by a key was in before.
    held_modes: HashMap<Control, (String, String)>,
    /// The groups in a mode for one action.
    for_once: BTreeSet<String>,
    /// The last position of each control read by its changes (`AbsoluteWrap`).
    positions: HashMap<Control, u16>,
    /// What is left of each encoder's scaled steps short of a whole one.
    remainders: HashMap<Control, StepCarry>,
}

/// What is read of a device ([`Reader::seen`]).
pub struct Seen<'r> {
    pub shifts: &'r Shifts,
    pub modes: &'r Modes,
    pressed: &'r HashMap<Control, (Shifts, Modes)>,
}

impl Seen<'_> {
    /// Whether `control` is held down.
    pub fn holds(&self, control: Control) -> bool {
        self.pressed.contains_key(&control)
    }
}

impl Reader {
    /// Keeps what `event` of `device` tells: where its control stands, if it is one that stays;
    /// whether it moved.
    pub fn tell(&mut self, device: &str, event: Event) -> bool {
        let reader = self.device(device);
        let moved = reader.told.insert(event.control, event.raw) != Some(event.raw);
        if moved {
            reader.still.remove(&event.control);
        } else {
            reader.still.insert(event.control);
        }
        moved
    }

    /// What the control of `event` of `device` drives by its place in the other layers and modes, and
    /// not in those it is read in now, with where it stands for each.
    pub fn driven_elsewhere(
        &self,
        mappings: &Mappings,
        device: &str,
        event: Event,
        wires: &Wires,
    ) -> Vec<(Target, f32)> {
        let Some(reader) = self.devices.get(device) else { return Vec::new() };
        let now = mappings.find(device, event, &reader.shifts, &reader.modes);
        let mut elsewhere = Vec::new();
        for mapping in mappings.on(device, event.control).filter(|m| m.is_placed()) {
            if now.is_some_and(|now| std::ptr::eq(now, mapping)) {
                continue;
            }
            let Some((_, place)) = reader.place(mapping) else { continue };
            let driven_now = |target: &Target| now.is_some_and(|now| now.driven(wires).any(|t| t == *target));
            elsewhere.extend(mapping.driven(wires).filter(|t| !driven_now(t)).map(|target| (target, place)));
        }
        elsewhere
    }

    /// Whether `mapping`, a control of `device` that has a place, tells again the one it told last: it
    /// was asked where it stands, or sends it now and then, and nobody moved it.
    pub fn stands_still(&self, device: &str, mapping: &ProfileControl) -> bool {
        let still = |control| self.devices.get(device).is_some_and(|d| d.still.contains(&control));
        let has_a_place =
            !mapping.encoding.is_relative() && (!mapping.control.is_key() || mapping.on_value.is_some());
        has_a_place && still(mapping.control) && mapping.fine_control().is_none_or(still)
    }

    /// Where the controls of `device` stand, as they last told it, for the targets `wanted` that
    /// `mappings` has them drive by their place, and those `wires` drives along: a fader's position, 1
    /// for a switch in its own. Read with no shift held, in the modes the device begins in: a control
    /// does several things by turns, and only the first of them is where it stands.
    pub fn standing(
        &self,
        mappings: &Mappings,
        device: &str,
        wires: &Wires,
        wanted: impl Fn(&Target) -> bool,
    ) -> Vec<(Target, f32)> {
        let Some(reader) = self.devices.get(device) else { return Vec::new() };
        reader.standing(mappings, device, &reader.first_modes, wires, wanted)
    }

    /// [`Reader::standing`], in the modes the device is in: for what its controls drive now.
    pub fn standing_now(
        &self,
        mappings: &Mappings,
        device: &str,
        wires: &Wires,
        wanted: impl Fn(&Target) -> bool,
    ) -> Vec<(Target, f32)> {
        let Some(reader) = self.devices.get(device) else { return Vec::new() };
        reader.standing(mappings, device, &reader.modes, wires, wanted)
    }

    /// `device` is gone: what was read of it no longer holds.
    pub fn forget(&mut self, device: &str) {
        self.devices.remove(device);
    }

    /// The action an event of `device` drives and its value; `None` when it drives none, is
    /// a shift or is the first half of a 14-bit value. Shift and the modes are read here: a
    /// mode key's mode is chosen before it is given, but for one waiting to know whether it is
    /// held ([`Reader::choose`]). A shift key with an action alone (`alone`) let go with no
    /// other control moved since it was pressed is given, at 0, for that action.
    pub fn read<'m>(
        &mut self,
        mappings: &'m Mappings,
        device: &str,
        event: Event,
    ) -> Option<(&'m Mapping, f32)> {
        let reader = self.device(device);
        if reader.alone.is_some_and(|shift| shift != event.control) {
            reader.alone = None;
        }
        let key = event.control.is_key();
        let released = key && event.raw == 0;
        let layer = released.then(|| reader.pressed.remove(&event.control)).flatten();
        let mapping = match &layer {
            Some((shifts, modes)) => mappings.find(device, event, shifts, modes),
            None => mappings.find(device, event, &reader.shifts, &reader.modes),
        }?;
        if key && !released {
            reader.pressed.insert(event.control, (reader.shifts.clone(), reader.modes.clone()));
        }
        if let Some(Target::Shift(name)) = mapping.target.target() {
            let held = event.raw > 0;
            let changed = match name {
                Some(name) if held => reader.shifts.names.insert(name.clone()),
                Some(name) => reader.shifts.names.remove(name),
                None => std::mem::replace(&mut reader.shifts.plain, held) != held,
            };
            if changed {
                reader.layer_changes = reader.layer_changes.wrapping_add(1);
            }
            if held {
                reader.alone = mapping.alone.is_some().then_some(event.control);
                return None;
            }
            return (reader.alone.take() == Some(event.control)).then_some((mapping, 0.0));
        }
        if let Some((group, mode)) = mapping.target.mode() {
            if mapping.hold.is_none() {
                reader.select(mapping, event, group, mode);
            }
            let value = if mapping.on_value.is_some() { 1.0 } else { mapping.encoding.value(event) };
            return Some((mapping, value));
        }
        if !released {
            for when in &mapping.when {
                if reader.for_once.remove(&when.group) {
                    reader.back_to_first(&when.group);
                }
            }
        }
        if mapping.encoding == Encoding::AbsoluteWrap {
            return reader.wrapped(mapping, event).map(|steps| (mapping, mapping.scaled(steps)));
        }
        match mapping.fine_control() {
            Some(fine) if event.control == fine => {
                let coarse = reader.coarse.get(&mapping.control).copied().unwrap_or(0);
                Some((mapping, mapping.position(wide(coarse, event.raw))))
            }
            Some(_) => {
                reader.coarse.insert(mapping.control, event.raw);
                None
            }
            None if mapping.on_value.is_some() => Some((mapping, 1.0)),
            None if mapping.encoding.is_relative() => {
                Some((mapping, mapping.scaled(mapping.encoding.value(event))))
            }
            None => Some((mapping, mapping.position(mapping.encoding.value(event)))),
        }
    }

    /// Whether a shift of `device` is held.
    pub fn shifted(&self, device: &str) -> bool {
        self.devices.get(device).is_some_and(|d| d.shifts.any())
    }

    /// The whole steps of `steps` of `control`, what falls short of one kept for the next.
    pub fn whole_steps(&mut self, device: &str, control: Control, steps: f32) -> i32 {
        self.device(device).remainders.entry(control).or_default().whole(steps)
    }

    /// What is read of `device` now: its shifts held, the modes its groups are in, its keys
    /// held.
    pub fn seen(&self, device: &str) -> Seen<'_> {
        static UNREAD: LazyLock<DeviceReader> = LazyLock::new(DeviceReader::default);
        let reader = self.devices.get(device).unwrap_or(&UNREAD);
        Seen { shifts: &reader.shifts, modes: &reader.modes, pressed: &reader.pressed }
    }

    /// How many times `device`'s shifts and mode keys changed the layer it reads: a change
    /// shows in another count.
    pub fn layer_changes(&self, device: &str) -> u32 {
        self.devices.get(device).map_or(0, |d| d.layer_changes)
    }

    /// Puts `device`'s groups in `modes`, those it starts in.
    pub fn set_modes(&mut self, device: &str, modes: Modes) {
        let reader = self.device(device);
        reader.first_modes = modes.clone();
        reader.modes = modes;
    }

    /// Puts `device`'s `group` in `mode` (a key held long enough, say).
    pub fn set_mode(&mut self, device: &str, group: &str, mode: &str) {
        self.device(device).change_mode(group, mode);
    }

    /// Chooses the mode of `key`, a mode key of `device` pressed and let go: one with a hold,
    /// let go before it.
    pub fn choose(&mut self, device: &str, key: &ProfileControl) {
        let Some((group, mode)) = key.target.mode() else { return };
        let reader = self.device(device);
        for raw in [127, 0] {
            reader.select(key, Event { control: key.control, raw }, group, mode);
        }
    }

    /// The keys of `device` held down.
    pub fn held(&self, device: &str) -> Vec<Control> {
        self.devices.get(device).map(|d| d.pressed.keys().copied().collect()).unwrap_or_default()
    }

    /// What is read of `device`: its name is copied once, on its first event, not on each.
    fn device(&mut self, device: &str) -> &mut DeviceReader {
        if !self.devices.contains_key(device) {
            self.devices.insert(device.to_owned(), DeviceReader::default());
        }
        self.devices.get_mut(device).expect("inserted above")
    }
}

/// The position of a 14-bit control, from its two halves.
fn wide(coarse: u16, fine: u16) -> f32 {
    f32::from(coarse << 7 | fine) / 16383.0
}

impl DeviceReader {
    /// See [`Reader::standing`]: in `modes`.
    fn standing(
        &self,
        mappings: &Mappings,
        device: &str,
        modes: &Modes,
        wires: &Wires,
        wanted: impl Fn(&Target) -> bool,
    ) -> Vec<(Target, f32)> {
        let no_shift = Shifts::default();
        let mut standing = Vec::new();
        for mapping in mappings.of(device).filter(|m| !m.encoding.is_relative()) {
            let Some((last, place)) = self.place(mapping) else { continue };
            let read = mappings.find(device, last, &no_shift, modes);
            if read.is_some_and(|m| std::ptr::eq(m, mapping)) {
                let driven = mapping.driven(wires).filter(|t| wanted(t));
                standing.extend(driven.map(|target| (target, place)));
            }
        }
        standing
    }

    /// Where the control of `mapping`, read by its place, was last told to stand, and the message
    /// that ended telling it.
    fn place(&self, mapping: &ProfileControl) -> Option<(Event, f32)> {
        let told = |control: Control| Some(Event { control, raw: *self.told.get(&control)? });
        let first = told(mapping.control)?;
        Some(match mapping.fine_control() {
            Some(fine) => {
                let last = told(fine)?;
                (last, mapping.position(wide(first.raw, last.raw)))
            }
            None if mapping.on_value.is_some() => (first, 1.0),
            None => (first, mapping.position(mapping.encoding.value(first))),
        })
    }

    /// A mode key pressed or let go: its mode chosen, for good, while held, or for one action.
    fn select(&mut self, key: &ProfileControl, event: Event, group: &str, mode: &str) {
        let pressed = event.raw > 0 || key.on_value.is_some();
        if key.held && !pressed {
            if let Some((group, before)) = self.held_modes.remove(&key.control) {
                self.change_mode(&group, &before);
            }
            return;
        }
        if !pressed {
            return;
        }
        if key.held {
            let before = self.modes.get(group).cloned().unwrap_or_default();
            self.held_modes.insert(key.control, (group.to_owned(), before));
        }
        if key.once {
            self.for_once.insert(group.to_owned());
        }
        self.change_mode(group, mode);
    }

    fn change_mode(&mut self, group: &str, mode: &str) {
        if self.modes.get(group).is_none_or(|m| m != mode) {
            self.modes.insert(group.to_owned(), mode.to_owned());
            self.layer_changes = self.layer_changes.wrapping_add(1);
        }
    }

    fn back_to_first(&mut self, group: &str) {
        if let Some(first) = self.first_modes.get(group).cloned() {
            self.change_mode(group, &first);
        }
    }

    /// The steps of a control read by its changes of position, the shortest way round; none
    /// on its first position.
    fn wrapped(&mut self, mapping: &ProfileControl, event: Event) -> Option<f32> {
        let range = 1 << event.control.bits();
        let before = self.positions.insert(mapping.control, event.raw)?;
        let change = (i32::from(event.raw) - i32::from(before)).rem_euclid(range);
        let steps = if change > range / 2 { change - range } else { change };
        (steps != 0).then_some(steps as f32)
    }
}

impl ProfileControl {
    /// An encoder's steps as they drive its action: multiplied by its scale, the other way
    /// for an inverted one.
    fn scaled(&self, steps: f32) -> f32 {
        let steps = steps * self.scale;
        if self.invert {
            -steps
        } else {
            steps
        }
    }
}

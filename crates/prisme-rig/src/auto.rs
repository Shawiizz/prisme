//! The wiring laid by itself: what a device plugged in is for, from what it is, so that nothing
//! has to be chosen. It fills what is missing, moves the sound to a device made for DJs where
//! nobody chose otherwise, and never takes a cable of the DJ's away.

use crate::device::{Device, DeviceKey};
use crate::ports::{Cable, Sink, Source, Span};
use crate::rig::{Rig, Role, Table};
use prisme_audio_io::Backend;
use serde::Serialize;
use std::cmp::Reverse;

/// What the wiring depends on besides the devices.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Context {
    /// How many decks there are.
    pub decks: usize,
    /// A phone or a tablet, which mixes itself: the controller plugged into it only sends what
    /// its faders and knobs do.
    pub mobile: bool,
}

/// How the decks are heard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Style {
    /// Through the software mixer: its channels, its master, its headphones.
    Software,
    /// Each on outputs of its own, to an external mixer.
    External,
}

/// What a device plugged in would do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(rename = "OfferPart"))]
pub enum Part {
    /// The sound moves to it.
    Sound,
    /// Its inputs come into the decks, the sound staying where it is.
    Inputs,
}

/// The least outputs an external mixer is given: two pairs.
const EXTERNAL_MIXER_OUTPUTS: usize = 4;

/// The pair of deck `deck` on a device with `channels` (the inputs that come into it, the outputs
/// for an external mixer): its own when each of the `decks` has one, else that of the deck it is
/// layered over, C over A and D over B, as the layers of a controller with two jogs.
pub fn layered_pair(deck: usize, decks: usize, channels: usize) -> usize {
    if channels >= 2 * decks {
        deck
    } else {
        deck % 2
    }
}

impl Rig {
    /// Lays the cables that are missing on the devices plugged in, and remembers them. The sound
    /// moves to a device made for DJs if the one it went to is away, or is the computer's own and
    /// nobody chose it. Whether the rig changed.
    pub fn autowire(&mut self, devices: &[Device], ctx: Context) -> bool {
        let before = self.clone();
        self.observe(devices);
        self.unplug_microphones(devices);
        let usable = self.usable(devices);
        if let Some(device) = self.better_home(&usable) {
            self.move_table(device, ctx);
        }
        let home = match self.home() {
            Some(home) => usable.iter().copied().find(|d| d.key == *home),
            None => self.best(&usable),
        };
        if let Some(home) = home {
            let suits = self.style_for(home, ctx);
            let chosen = self.by_hand && !home.all_in_one();
            if !chosen && self.style_laid(ctx).is_some_and(|laid| laid != suits) {
                self.take_table_off();
            }
            self.lay(self.style_laid(ctx).unwrap_or(suits), home, ctx);
        }
        *self != before
    }

    /// Whether what comes in by `device`, a controller, is its microphone alone.
    pub fn has_only_a_microphone(&self, device: &Device) -> bool {
        device.controller.is_some() && self.line_inputs_of(device) == 0
    }

    /// Cuts the cables from a controller's microphone into the decks.
    fn unplug_microphones(&mut self, devices: &[Device]) {
        let only_one = devices.iter().filter(|d| self.has_only_a_microphone(d));
        let microphones: Vec<&DeviceKey> = only_one.map(|d| &d.key).collect();
        self.cables.retain(|c| match (&c.from, &c.to) {
            (Source::Input { device, .. }, Sink::Deck { .. }) => !microphones.contains(&device),
            _ => true,
        });
    }

    /// Whether the DJ may have an external mixer plugged into the device the sound goes to: one
    /// with outputs for two decks, but the computer's or a controller's that Prisme mixes for,
    /// which are the speakers' and the headphones'.
    pub fn may_mix_outside(&self, devices: &[Device]) -> bool {
        let home = self.home().and_then(|home| devices.iter().find(|d| d.key == *home));
        home.is_some_and(|d| !d.all_in_one() && !d.computer && self.outputs_of(d) >= EXTERNAL_MIXER_OUTPUTS)
    }

    /// Wires the decks as the DJ says (`style`) on the device the sound goes to: the table is laid
    /// again.
    pub fn set_style(&mut self, style: Style, devices: &[Device], ctx: Context) {
        let usable = self.usable(devices);
        let home = self.home().and_then(|home| usable.iter().copied().find(|d| d.key == *home));
        let Some(home) = home.or_else(|| self.best(&usable)) else { return };
        self.take_table_off();
        self.lay(style, home, ctx);
        self.by_hand = true;
    }

    /// Brings in `device`, which the DJ chose, for what it is good for beside the others: if a
    /// controller mixes already, its inputs come into the decks no controller drives, or into them
    /// all; else the sound moves to it. The others are not asked about again until they are plugged
    /// in anew.
    pub fn adopt(&mut self, device: &Device, devices: &[Device], ctx: Context) {
        self.accept(&device.key);
        match self.part_of(device, &self.usable(devices), ctx) {
            Part::Inputs => {
                let driven = |deck: &u8| devices.iter().any(|d| d.drives(*deck));
                let (driven, free): (Vec<u8>, Vec<u8>) = (0..ctx.decks as u8).partition(driven);
                self.plug_into(device, if free.is_empty() { &driven } else { &free }, ctx);
            }
            Part::Sound => self.move_table(device, ctx),
        }
        self.passed = devices.iter().map(|d| d.key.clone()).filter(|key| *key != device.key).collect();
    }

    /// The devices plugged in that nothing is cabled to and that would do better than what is
    /// there, with what each would do: the DJ is asked about them.
    pub fn offers<'a>(&self, devices: &'a [Device], ctx: Context) -> Vec<(&'a Device, Part)> {
        let usable = self.usable(devices);
        let home = self.home().and_then(|home| usable.iter().copied().find(|d| d.key == *home));
        let served = home.is_some_and(|home| self.is_for_djs(home));
        usable
            .iter()
            .copied()
            .filter(|d| self.is_for_djs(d) && !self.uses(&d.key) && !self.passed.contains(&d.key))
            .map(|d| (d, self.part_of(d, &usable, ctx)))
            .filter(|(d, part)| *part == Part::Inputs || d.all_in_one() || !served)
            .collect()
    }

    /// Plugs the inputs of `device` into the decks that take nothing in: deck A on 1-2, B on 3-4,
    /// and the decks beyond them on the same pairs if there are no more. Whether it has inputs.
    pub fn plug_decks(&mut self, device: &Device, ctx: Context) -> bool {
        self.plug_into(device, &Vec::from_iter(0..ctx.decks as u8), ctx);
        self.line_inputs_of(device) >= 2
    }

    /// Plugs the inputs of `device` into those of `decks` that take nothing in, though the DJ cut
    /// them.
    fn plug_into(&mut self, device: &Device, decks: &[u8], ctx: Context) {
        self.unwired.retain(|role| !matches!(role, Role::Input { deck } if decks.contains(deck)));
        self.lay_inputs(device, decks, ctx);
    }

    /// The device whose inputs go to the decks when they are asked for: the one the sound plays on
    /// if it has inputs, else the one with the most.
    pub fn input_device<'a>(&self, devices: &'a [Device]) -> Option<&'a Device> {
        let home = self.home().and_then(|home| devices.iter().find(|d| d.key == *home));
        home.filter(|d| self.line_inputs_of(d) >= 2).or_else(|| {
            devices
                .iter()
                .filter(|d| self.line_inputs_of(d) >= 2)
                .max_by_key(|d| (self.is_for_djs(d), self.line_inputs_of(d), Reverse(d.key.clone())))
        })
    }

    /// Whether `device` is made for DJs: a controller with no mixer of its own, or an interface
    /// for turntables and mixers.
    pub fn is_for_djs(&self, device: &Device) -> bool {
        let driver = self.setup_of(&device.key).driver;
        device.outputs(driver) >= 2 && (device.all_in_one() || device.dj_interface(driver))
    }

    fn usable<'a>(&self, devices: &'a [Device]) -> Vec<&'a Device> {
        devices.iter().filter(|d| !self.declined.contains(&d.key)).collect()
    }

    fn outputs_of(&self, device: &Device) -> usize {
        device.outputs(self.setup_of(&device.key).driver)
    }

    fn line_inputs_of(&self, device: &Device) -> usize {
        device.line_inputs(self.setup_of(&device.key).driver)
    }

    /// Where the sound goes when it goes nowhere yet.
    fn best<'a>(&self, usable: &[&'a Device]) -> Option<&'a Device> {
        usable.iter().copied().filter(|d| self.outputs_of(d) >= 2).max_by_key(|d| {
            (self.uses(&d.key), d.all_in_one(), self.is_for_djs(d), d.computer, Reverse(d.key.clone()))
        })
    }

    /// The device made for DJs the sound moves to by itself, if it should.
    fn better_home<'a>(&self, usable: &[&'a Device]) -> Option<&'a Device> {
        let home = self.home()?;
        let settled = match usable.iter().find(|d| d.key == *home) {
            Some(device) => self.by_hand || self.is_for_djs(device),
            None => self.is_heard(usable),
        };
        if settled {
            return None;
        }
        usable
            .iter()
            .copied()
            .filter(|d| self.is_for_djs(d))
            .max_by_key(|d| (d.all_in_one(), Reverse(d.key.clone())))
    }

    /// Whether the audience hears the decks on one of `devices`.
    fn is_heard(&self, devices: &[&Device]) -> bool {
        self.cables.iter().any(|c| match (&c.from, &c.to) {
            (Source::Master | Source::Deck { .. }, Sink::Output { device, .. }) => {
                devices.iter().any(|d| d.key == *device)
            }
            _ => false,
        })
    }

    /// What `device` would do beside the others: feed the decks if a controller that mixes is
    /// there and some deck takes nothing in, else play the sound.
    fn part_of(&self, device: &Device, usable: &[&Device], ctx: Context) -> Part {
        let mixes = self.home().is_some_and(|home| usable.iter().any(|d| d.key == *home && d.all_in_one()));
        let hungry = (0..ctx.decks as u8).any(|deck| self.cables_to(&Sink::Deck { deck }).next().is_none());
        if mixes && !device.all_in_one() && self.line_inputs_of(device) >= 2 && hungry {
            Part::Inputs
        } else {
            Part::Sound
        }
    }

    /// How the decks that have a route are heard, if any: through the software mixer if one is,
    /// else on outputs of its own.
    fn style_laid(&self, ctx: Context) -> Option<Style> {
        let routed = |to: fn(&Sink) -> bool| {
            self.cables.iter().any(|c| match c.from {
                Source::Deck { deck } => usize::from(deck) < ctx.decks && to(&c.to),
                _ => false,
            })
        };
        if routed(|to| matches!(to, Sink::Mixer { .. })) {
            Some(Style::Software)
        } else {
            routed(|to| matches!(to, Sink::Output { .. })).then_some(Style::External)
        }
    }

    /// An external mixer on an interface made for DJs; the software mixer anywhere else: where
    /// Prisme has to mix (a phone, a controller with no mixer of its own), and on the speakers
    /// of a computer.
    fn style_for(&self, home: &Device, ctx: Context) -> Style {
        let external = !ctx.mobile
            && !home.all_in_one()
            && self.is_for_djs(home)
            && self.outputs_of(home) >= EXTERNAL_MIXER_OUTPUTS;
        if external {
            Style::External
        } else {
            Style::Software
        }
    }

    /// Takes the table's cables off.
    fn take_table_off(&mut self) -> Table {
        let of_the_table = |role: &Role| matches!(role, Role::Deck { .. } | Role::Master | Role::Headphones);
        Table {
            cables: self.cables.extract_if(.., |c| c.of_the_table()).collect(),
            unwired: self.unwired.extract_if(.., |role| of_the_table(role)).collect(),
            by_hand: std::mem::take(&mut self.by_hand),
        }
    }

    /// Moves the sound to `device`: the table is kept for when it comes back to the device it
    /// leaves, and laid on this one as it was there, else as it suits it.
    fn move_table(&mut self, device: &Device, ctx: Context) {
        let left = self.home().cloned();
        let table = self.take_table_off();
        if let Some(left) = left.filter(|left| *left != device.key) {
            self.tables.insert(left, table);
        }
        let kept = self.tables.remove(&device.key).unwrap_or_default();
        self.cables.extend(kept.cables);
        self.unwired.extend(kept.unwired);
        self.by_hand = kept.by_hand;
        self.lay(self.style_laid(ctx).unwrap_or_else(|| self.style_for(device, ctx)), device, ctx);
    }

    /// Fills what has no cable on `home`, the decks heard as `style` says.
    fn lay(&mut self, style: Style, home: &Device, ctx: Context) {
        let driver = self.setup_of(&home.key).driver;
        let outputs = home.outputs(driver);
        let on_home = |pair: usize| Sink::Output { device: home.key.clone(), span: Span::pair(pair as u16) };
        let fits = |pair: usize| 2 * pair + 2 <= outputs;
        for deck in 0..ctx.decks {
            let from = Source::Deck { deck: deck as u8 };
            if self.cables_from(&from).next().is_some() || self.is_unwired(Role::Deck { deck: deck as u8 }) {
                continue;
            }
            let pair = layered_pair(deck, ctx.decks, outputs);
            let to = if style == Style::External && fits(pair) {
                on_home(pair)
            } else {
                Sink::Mixer { deck: deck as u8 }
            };
            let _ = self.lay_cable(Cable { from, to }, ctx.decks);
        }
        let mixed = self.style_laid(ctx) == Some(Style::Software);
        let plays =
            |rig: &Self, from: &Source| rig.cables_from(from).any(|c| matches!(c.to, Sink::Output { .. }));
        if mixed && fits(0) && !self.is_unwired(Role::Master) && !plays(self, &Source::Master) {
            let _ = self.lay_cable(Cable { from: Source::Master, to: on_home(0) }, ctx.decks);
        }
        if !self.is_unwired(Role::Headphones) && !plays(self, &Source::Headphones) {
            let pair = if mixed {
                (home.all_in_one() || home.dj_interface(driver)).then_some(1)
            } else {
                let last = layered_pair(ctx.decks - 1, ctx.decks, outputs);
                (home.driver(driver).is_some_and(|d| d.backend == Backend::Asio)).then_some(last + 1)
            };
            if let Some(pair) = pair.filter(|&pair| fits(pair)) {
                let _ = self.lay_cable(Cable { from: Source::Headphones, to: on_home(pair) }, ctx.decks);
            }
        }
        if home.dj_interface(driver) && !home.all_in_one() {
            self.lay_inputs(home, &Vec::from_iter(0..ctx.decks as u8), ctx);
        }
    }

    /// Plugs the inputs of `device` into those of `decks` that take nothing in, those the DJ cut
    /// left alone.
    fn lay_inputs(&mut self, device: &Device, decks: &[u8], ctx: Context) {
        let inputs = self.line_inputs_of(device);
        for &deck in decks {
            let to = Sink::Deck { deck };
            let pair = layered_pair(usize::from(deck), ctx.decks, inputs);
            let left = self.is_unwired(Role::Input { deck });
            if left || 2 * pair + 2 > inputs || self.cables_to(&to).next().is_some() {
                continue;
            }
            let from = Source::Input { device: device.key.clone(), span: Span::pair(pair as u16) };
            let _ = self.lay_cable(Cable { from, to }, ctx.decks);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device::testing::{card, controller, driver};

    const TWO: Context = Context { decks: 2, mobile: false };
    const FOUR: Context = Context { decks: 4, mobile: false };

    fn key(name: &str) -> DeviceKey {
        DeviceKey::new(name)
    }

    fn out(device: &str, pair: u16) -> Sink {
        Sink::Output { device: key(device), span: Span::pair(pair) }
    }

    fn input(device: &str, pair: u16) -> Source {
        Source::Input { device: key(device), span: Span::pair(pair) }
    }

    /// The computer's own output.
    fn speakers() -> Device {
        Device { computer: true, ..card("Speakers", 2, 0) }
    }

    fn umc() -> Device {
        card("UMC404HD", 4, 4)
    }

    fn flx4() -> Device {
        controller("DDJ-FLX4", 4, true)
    }

    fn wired(devices: &[Device], ctx: Context) -> Rig {
        let mut rig = Rig::default();
        rig.autowire(devices, ctx);
        rig
    }

    fn has(rig: &Rig, from: Source, to: Sink) -> bool {
        rig.cables.contains(&Cable { from, to })
    }

    fn mixed(rig: &Rig, deck: u8) -> bool {
        has(rig, Source::Deck { deck }, Sink::Mixer { deck })
    }

    fn into_deck(rig: &Rig, deck: u8) -> Option<Source> {
        rig.cables_to(&Sink::Deck { deck }).next().map(|c| c.from.clone())
    }

    fn home(rig: &Rig) -> Option<&str> {
        rig.home().map(DeviceKey::as_str)
    }

    fn offered(rig: &Rig, devices: &[Device]) -> Vec<(String, Part)> {
        rig.offers(devices, TWO).into_iter().map(|(d, part)| (d.name.clone(), part)).collect()
    }

    #[test]
    fn a_controller_with_no_mixer_of_its_own_gets_the_software_mixer_on_its_card() {
        let rig = wired(&[flx4()], TWO);
        assert!(mixed(&rig, 0) && mixed(&rig, 1));
        assert!(has(&rig, Source::Master, out("DDJ-FLX4", 0)));
        assert!(has(&rig, Source::Headphones, out("DDJ-FLX4", 1)));
        assert_eq!(rig.cables.len(), 4);
        assert!(!rig.by_hand);
    }

    #[test]
    fn a_dj_interface_gets_an_external_mixer_a_pair_for_each_deck() {
        let rig = wired(&[umc()], TWO);
        assert!(has(&rig, Source::Deck { deck: 0 }, out("UMC404HD", 0)));
        assert!(has(&rig, Source::Deck { deck: 1 }, out("UMC404HD", 1)));
        assert!(rig.cables_from(&Source::Headphones).next().is_none(), "both pairs go to the mixer");
        assert!(!mixed(&rig, 0));
        assert!(rig.cables_from(&Source::Master).next().is_none());
    }

    #[test]
    fn an_asio_interface_with_more_outputs_has_its_headphones_after_the_decks() {
        let big = || Device { drivers: vec![driver(Backend::Asio, 10, 10)], ..card("Big", 10, 10) };
        assert!(has(&wired(&[big()], TWO), Source::Headphones, out("Big", 2)), "the preview on 5-6");
        assert!(
            has(&wired(&[big()], FOUR), Source::Headphones, out("Big", 4)),
            "after the four decks' pairs"
        );
    }

    #[test]
    fn a_computer_with_two_outputs_or_a_surround_card_mixes_itself_without_headphones() {
        for outputs in [2, 6, 8] {
            let rig = wired(&[card("Speakers", outputs, 0)], TWO);
            assert!(mixed(&rig, 0) && mixed(&rig, 1), "{outputs} outputs");
            assert!(has(&rig, Source::Master, out("Speakers", 0)));
            assert!(rig.cables_from(&Source::Headphones).next().is_none(), "no headphones on {outputs}");
        }
    }

    #[test]
    fn an_interface_made_for_djs_comes_into_the_decks_unless_the_dj_cut_that() {
        let mut rig = wired(&[umc()], FOUR);
        let pairs = [0, 1, 0, 1].map(|pair| Some(input("UMC404HD", pair)));
        assert_eq!([0, 1, 2, 3].map(|d| into_deck(&rig, d)), pairs, "C over A, D over B");
        rig.disconnect(&input("UMC404HD", 1), &Sink::Deck { deck: 1 });
        rig.autowire(&[umc()], FOUR);
        assert_eq!(into_deck(&rig, 1), None, "cut: not laid again");
        rig.connect(Source::Simulated, Sink::Deck { deck: 0 }, 4).unwrap();
        rig.autowire(&[umc()], FOUR);
        assert_eq!(into_deck(&rig, 0), Some(Source::Simulated), "what comes in already is left");
        assert!(rig.plug_decks(&umc(), FOUR));
        assert_eq!(into_deck(&rig, 1), Some(input("UMC404HD", 1)), "asked for again");
        assert_eq!(into_deck(&rig, 0), Some(Source::Simulated));
        let eight = card("Big", 8, 8);
        let mut rig = Rig::default();
        rig.plug_decks(&eight, FOUR);
        assert_eq!([0, 1, 2, 3].map(|d| into_deck(&rig, d)), [0, 1, 2, 3].map(|p| Some(input("Big", p))));
        assert!(!Rig::default().plug_decks(&speakers(), TWO), "no inputs");
    }

    #[test]
    fn nothing_comes_into_the_decks_of_a_controller_or_a_computer_by_itself() {
        for devices in [vec![flx4(), card("Speakers", 2, 2)], vec![card("Speakers", 2, 2)]] {
            let rig = wired(&devices, TWO);
            assert_eq!([0, 1].map(|d| into_deck(&rig, d)), [None, None]);
        }
    }

    #[test]
    fn a_phone_mixes_itself_even_with_an_interface() {
        let rig = wired(&[umc()], Context { decks: 2, mobile: true });
        assert!(mixed(&rig, 0) && mixed(&rig, 1));
        assert!(has(&rig, Source::Headphones, out("UMC404HD", 1)));
    }

    #[test]
    fn four_decks_on_four_outputs_share_the_pairs_of_the_first_two() {
        let rig = wired(&[umc()], FOUR);
        for (deck, pair) in [(0, 0), (1, 1), (2, 0), (3, 1)] {
            assert!(has(&rig, Source::Deck { deck }, out("UMC404HD", pair)));
        }
    }

    #[test]
    fn the_sound_goes_to_the_best_device_there_is() {
        assert_eq!(home(&wired(&[speakers(), card("HDMI", 2, 0)], TWO)), Some("Speakers"), "the default");
        assert_eq!(home(&wired(&[speakers(), umc()], TWO)), Some("UMC404HD"));
        assert_eq!(home(&wired(&[umc(), flx4(), speakers()], TWO)), Some("DDJ-FLX4"));
    }

    #[test]
    fn nothing_the_dj_cabled_is_moved_or_laid_again() {
        let mut rig = wired(&[flx4()], TWO);
        rig.disconnect(&Source::Headphones, &out("DDJ-FLX4", 1));
        rig.connect(Source::Master, out("DDJ-FLX4", 1), 2).unwrap();
        let before = rig.cables.clone();
        assert!(!rig.autowire(&[flx4()], TWO), "no change at all");
        assert_eq!(rig.cables, before);
        assert!(rig.is_unwired(Role::Headphones));
    }

    #[test]
    fn it_lays_the_same_wiring_again_and_again() {
        let devices = [umc(), flx4()];
        let mut rig = Rig::default();
        assert!(rig.autowire(&devices, TWO));
        assert!(!rig.autowire(&devices, TWO));
    }

    #[test]
    fn a_cable_to_a_device_away_waits_for_it_with_none_laid_beside() {
        let mut rig = wired(&[flx4(), speakers()], TWO);
        let before = rig.cables.clone();
        rig.autowire(&[speakers()], TWO);
        assert_eq!(rig.cables, before, "the sound would play twice once the controller is back");
    }

    #[test]
    fn the_sound_leaves_the_computers_speakers_for_a_device_made_for_djs() {
        let mut rig = wired(&[speakers()], TWO);
        rig.autowire(&[speakers(), flx4()], TWO);
        assert_eq!(home(&rig), Some("DDJ-FLX4"));
        assert!(!rig.uses(&key("Speakers")));
    }

    #[test]
    fn the_sound_stays_where_the_dj_put_it_while_the_device_is_there() {
        let mut rig = wired(&[flx4(), speakers()], TWO);
        rig.connect(Source::Master, out("Speakers", 0), 2).unwrap();
        rig.disconnect(&Source::Master, &out("DDJ-FLX4", 0));
        assert!(rig.by_hand);
        rig.autowire(&[flx4(), speakers()], TWO);
        assert_eq!(home(&rig), Some("Speakers"));
        assert!(!has(&rig, Source::Master, out("DDJ-FLX4", 0)));
    }

    #[test]
    fn the_table_of_each_device_is_found_again_as_the_dj_left_it() {
        let mut rig = wired(&[umc()], TWO);
        rig.disconnect(&Source::Deck { deck: 1 }, &out("UMC404HD", 1));
        rig.connect(Source::Headphones, out("UMC404HD", 1), 2).unwrap();
        // the interface left at home, the controller plugged in
        rig.autowire(&[flx4()], TWO);
        assert_eq!(home(&rig), Some("DDJ-FLX4"));
        assert!(mixed(&rig, 0) && mixed(&rig, 1) && !rig.by_hand);
        // and back
        rig.autowire(&[umc()], TWO);
        assert_eq!(home(&rig), Some("UMC404HD"));
        assert!(rig.by_hand && !mixed(&rig, 0) && !mixed(&rig, 1));
        assert!(has(&rig, Source::Headphones, out("UMC404HD", 1)));
        assert!(rig.is_unwired(Role::Deck { deck: 1 }));
        assert_eq!(into_deck(&rig, 0), Some(input("UMC404HD", 0)));
    }

    #[test]
    fn a_controller_known_after_its_card_gets_the_mixer_it_needs() {
        let card_alone = card("DDJ-FLX4", 4, 2);
        let mut rig = wired(&[card_alone], TWO);
        assert!(!mixed(&rig, 0), "taken for an interface");
        assert!(into_deck(&rig, 0).is_some());
        rig.autowire(&[flx4()], TWO);
        assert_eq!(rig.cables, wired(&[flx4()], TWO).cables);
    }

    #[test]
    fn a_controller_prisme_mixes_for_sends_no_deck_to_a_mixer_nor_its_microphone_into_one() {
        let mut rig = wired(&[flx4(), speakers()], TWO);
        rig.set_style(Style::External, &[flx4()], TWO);
        rig.connect(input("DDJ-FLX4", 0), Sink::Deck { deck: 0 }, 2).unwrap();
        assert!(rig.by_hand && !mixed(&rig, 0));
        rig.autowire(&[flx4(), speakers()], TWO);
        assert_eq!(rig.cables, wired(&[flx4()], TWO).cables);
        assert!(!rig.by_hand);
        assert_eq!(rig.input_device(&[flx4()]).map(|d| &d.name), None, "a turntable has nowhere to go");
        assert!(!rig.plug_decks(&flx4(), TWO));
    }

    #[test]
    fn an_external_mixer_goes_on_an_interface_and_neither_on_a_controller_nor_on_the_computer() {
        let asked = |device: Device| wired(std::slice::from_ref(&device), TWO).may_mix_outside(&[device]);
        assert!(asked(umc()) && asked(controller("DDJ-1000", 4, false)));
        assert!(!asked(flx4()) && !asked(speakers()) && !asked(card("Two", 2, 2)));
        assert!(!asked(Device { drivers: vec![driver(Backend::Wasapi, 6, 0)], ..speakers() }));
    }

    #[test]
    fn a_device_declined_is_not_wired_and_leaves_its_place_to_the_others() {
        let mut rig = wired(&[flx4(), speakers()], TWO);
        rig.decline(&key("DDJ-FLX4"));
        rig.autowire(&[flx4(), speakers()], TWO);
        assert_eq!(home(&rig), Some("Speakers"));
        assert!(!rig.uses(&key("DDJ-FLX4")));
        assert!(offered(&rig, &[flx4(), speakers()]).is_empty());
    }

    #[test]
    fn a_device_forgotten_leaves_its_place_to_the_others() {
        let mut rig = wired(&[umc()], TWO);
        rig.connect(Source::Headphones, out("UMC404HD", 1), 2).unwrap();
        rig.forget(&key("UMC404HD"));
        rig.autowire(&[speakers()], TWO);
        assert_eq!(home(&rig), Some("Speakers"));
        assert!(mixed(&rig, 0) && has(&rig, Source::Master, out("Speakers", 0)));
    }

    #[test]
    fn nothing_is_wired_without_a_device_with_outputs() {
        assert!(wired(&[], TWO).cables.is_empty());
        assert!(wired(&[card("Line in", 0, 2)], TWO).cables.is_empty());
    }

    #[test]
    fn the_style_the_dj_chose_is_kept() {
        let six = Device { drivers: vec![driver(Backend::Asio, 6, 4)], ..card("Six", 6, 4) };
        let mut rig = wired(std::slice::from_ref(&six), TWO);
        assert!(!mixed(&rig, 0));
        rig.set_style(Style::Software, std::slice::from_ref(&six), TWO);
        assert!(mixed(&rig, 0) && mixed(&rig, 1));
        assert!(has(&rig, Source::Master, out("Six", 0)));
        assert!(!has(&rig, Source::Deck { deck: 0 }, out("Six", 0)));
        assert!(!rig.autowire(std::slice::from_ref(&six), TWO), "though another suits the device");
        rig.set_style(Style::External, std::slice::from_ref(&six), TWO);
        assert!(!mixed(&rig, 0) && has(&rig, Source::Deck { deck: 1 }, out("Six", 1)));
        assert!(rig.cables_from(&Source::Master).next().is_none());
    }

    #[test]
    fn the_decks_take_in_the_card_the_sound_plays_on_else_the_one_with_most_inputs() {
        let devices = [speakers(), umc(), card("Big", 8, 8), card("Microphone", 0, 2)];
        let chosen = |rig: &Rig, devices: &[Device]| rig.input_device(devices).map(|d| d.name.clone());
        assert_eq!(chosen(&Rig::default(), &devices).as_deref(), Some("UMC404HD"), "made for it");
        assert_eq!(chosen(&wired(&[umc()], TWO), &devices).as_deref(), Some("UMC404HD"));
        assert_eq!(chosen(&wired(&[speakers()], TWO), &devices[3..]).as_deref(), Some("Microphone"));
        assert_eq!(chosen(&Rig::default(), &devices[..1]), None);
    }

    #[test]
    fn an_interface_beside_a_controller_that_mixes_only_comes_into_the_decks() {
        let devices = [flx4(), umc()];
        let mut rig = wired(&devices, TWO);
        assert_eq!(offered(&rig, &devices), [("UMC404HD".into(), Part::Inputs)]);
        rig.adopt(&umc(), &devices, TWO);
        assert_eq!(home(&rig), Some("DDJ-FLX4"), "the sound stays on the controller");
        assert!(mixed(&rig, 0));
        assert_eq!([0, 1].map(|d| into_deck(&rig, d)), [0, 1].map(|p| Some(input("UMC404HD", p))));
        assert!(offered(&rig, &devices).is_empty());
    }

    #[test]
    fn an_interface_beside_a_controller_comes_into_the_decks_it_does_not_drive_if_there_are_some() {
        let devices = [flx4(), umc()];
        let mut rig = wired(&devices, FOUR);
        rig.adopt(&umc(), &devices, FOUR);
        let turntables = [None, None, Some(input("UMC404HD", 0)), Some(input("UMC404HD", 1))];
        assert_eq!([0, 1, 2, 3].map(|d| into_deck(&rig, d)), turntables, "the controller has A and B");
        assert!(rig.plug_decks(&umc(), FOUR), "asked for every deck");
        assert_eq!(into_deck(&rig, 0), Some(input("UMC404HD", 0)));
    }

    #[test]
    fn a_controller_plugged_in_beside_an_interface_takes_the_sound_and_leaves_it_the_decks_inputs() {
        let devices = [flx4(), umc()];
        let mut rig = wired(&[umc()], TWO);
        assert_eq!(offered(&rig, &devices), [("DDJ-FLX4".into(), Part::Sound)]);
        rig.adopt(&flx4(), &devices, TWO);
        assert_eq!(home(&rig), Some("DDJ-FLX4"));
        assert_eq!(into_deck(&rig, 0), Some(input("UMC404HD", 0)));
        assert!(offered(&rig, &devices).is_empty(), "the interface still serves");
    }

    #[test]
    fn a_device_passed_over_is_asked_about_again_only_once_plugged_in_anew() {
        let other = card("Other DJ", 4, 0);
        let devices = [umc(), other.clone(), speakers()];
        let mut rig = Rig::default();
        rig.autowire(&[speakers()], TWO);
        rig.connect(Source::Master, out("Speakers", 0), 2).unwrap();
        assert_eq!(offered(&rig, &devices).len(), 2);
        rig.adopt(&umc(), &devices, TWO);
        assert!(offered(&rig, &devices).is_empty());
        rig.decline(&key("UMC404HD"));
        rig.autowire(&devices[2..], TWO);
        assert_eq!(offered(&rig, &devices), [("Other DJ".into(), Part::Sound)]);
    }

    #[test]
    fn a_surround_card_or_a_headset_is_never_asked_about() {
        let devices = [speakers(), card("HDMI", 8, 0), card("Headset", 2, 1)];
        assert!(offered(&wired(&devices, TWO), &devices).is_empty());
    }
}

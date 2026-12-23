//! The wiring laid by itself: what a device plugged in is for, from what it is, so that nothing
//! has to be chosen. It fills what is missing and never takes a cable of the DJ's away.

use crate::device::Device;
use crate::ports::{Sink, Source, Span};
use crate::rig::{Rig, Role};
use prisme_audio_io::Backend;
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

/// The least outputs an external mixer is given: two pairs.
const EXTERNAL_MIXER_OUTPUTS: usize = 4;

/// The pair of deck `deck` on a device with `channels` (the inputs for its turntable, the outputs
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
    /// Lays the cables the roles lack on the devices plugged in, and remembers them. Whether
    /// the rig changed.
    pub fn autowire(&mut self, devices: &[Device], ctx: Context) -> bool {
        let before = self.clone();
        self.observe(devices);
        let usable: Vec<&Device> = devices.iter().filter(|d| !self.declined.contains(&d.key)).collect();
        if let Some(home) = self.home(&usable) {
            let style = self.style_in_use(&usable, ctx).unwrap_or_else(|| self.style_for(home, ctx));
            self.lay(style, home, &usable, ctx);
        }
        *self != before
    }

    /// Wires the decks as `style` says, the table's cables laid again: the DJ's cables to and
    /// from the decks, the master, the headphones and the booth are replaced.
    pub fn set_style(&mut self, style: Style, devices: &[Device], ctx: Context) {
        let usable: Vec<&Device> = devices.iter().filter(|d| !self.declined.contains(&d.key)).collect();
        let Some(home) = self.home(&usable) else { return };
        self.lay_table(style, home, &usable, ctx);
    }

    /// Moves the sound to `device`: the table's cables are laid again on it, as it suits it (a
    /// controller with no mixer of its own gets the software mixer, an interface for DJs an
    /// external one unless the DJ wants Prisme's).
    pub fn adopt(&mut self, device: &Device, devices: &[Device], ctx: Context) {
        self.accept(&device.key);
        let usable: Vec<&Device> = devices.iter().filter(|d| !self.declined.contains(&d.key)).collect();
        let style = self.style_for(device, ctx);
        self.lay_table(style, device, &usable, ctx);
    }

    /// The devices plugged in that would play better than where the sound goes: nothing is cabled
    /// to them, they have the outputs for it, and they are made for it (a controller with no
    /// mixer of its own, an interface for DJs) while the master goes elsewhere.
    pub fn suggested<'a>(&self, devices: &'a [Device]) -> Vec<&'a Device> {
        devices
            .iter()
            .filter(|d| !self.declined.contains(&d.key) && !self.uses(&d.key))
            .filter(|d| {
                let driver = self.setup_of(&d.key).driver;
                d.outputs(driver) >= 2 && (d.all_in_one() || d.dj_interface(driver))
            })
            .collect()
    }

    fn lay_table(&mut self, style: Style, home: &Device, usable: &[&Device], ctx: Context) {
        self.cables.retain(|c| {
            !matches!(
                (&c.from, &c.to),
                (Source::Deck { .. }, Sink::Mixer { .. } | Sink::Output { .. })
                    | (Source::Master | Source::Headphones | Source::Booth, Sink::Output { .. })
            )
        });
        self.unwired.retain(|r| !matches!(r, Role::Deck { .. } | Role::Master | Role::Headphones));
        self.lay(style, home, usable, ctx);
    }

    /// Puts the turntables of the decks on the inputs of `device`: deck A on 1-2, B on 3-4, and
    /// the decks beyond them on the same pairs if there are no more. Whether it has inputs.
    pub fn turntables_on(&mut self, device: &Device, ctx: Context) -> bool {
        let inputs = device.inputs(self.setup_of(&device.key).driver);
        if inputs < 2 {
            return false;
        }
        for deck in 0..ctx.decks {
            let pair = layered_pair(deck, ctx.decks, inputs);
            if 2 * pair + 2 <= inputs {
                let from = Source::Input { device: device.key.clone(), span: Span::pair(pair as u16) };
                let _ = self.connect(from, Sink::Turntable { deck: deck as u8 }, ctx.decks);
            }
        }
        true
    }

    /// The device the turntables are put on: the one the master goes to if it has inputs, else
    /// the one with the most.
    pub fn turntable_device<'a>(&self, devices: &'a [Device]) -> Option<&'a Device> {
        let inputs = |d: &&Device| d.inputs(self.setup_of(&d.key).driver);
        let master_on = self.cables.iter().find_map(|c| match (&c.from, &c.to) {
            (Source::Master | Source::Deck { .. }, Sink::Output { device, .. }) => {
                devices.iter().find(|d| d.key == *device)
            }
            _ => None,
        });
        master_on.filter(|d| inputs(d) >= 2).or_else(|| {
            devices.iter().filter(|d| inputs(d) >= 2).max_by_key(|d| (inputs(d), Reverse(d.key.clone())))
        })
    }

    /// The device the sound goes to: the one the master goes to already, else the best one
    /// there is: the card already wired for the turntables, a controller with no mixer of its
    /// own, an interface made for DJs, the system's default.
    fn home<'a>(&self, usable: &[&'a Device]) -> Option<&'a Device> {
        let master_on = self.cables.iter().find_map(|c| match (&c.from, &c.to) {
            (Source::Master, Sink::Output { device, .. }) => {
                usable.iter().find(|d| d.key == *device).copied()
            }
            _ => None,
        });
        master_on.or_else(|| {
            usable.iter().copied().filter(|d| d.outputs(self.setup_of(&d.key).driver) >= 2).max_by_key(|d| {
                let driver = self.setup_of(&d.key).driver;
                (
                    self.uses(&d.key),
                    d.all_in_one(),
                    d.dj_interface(driver),
                    d.is_default,
                    Reverse(d.key.clone()),
                )
            })
        })
    }

    /// How the decks that have a route are heard, if any: through the software mixer if one is,
    /// else on outputs of its own.
    fn style_in_use(&self, usable: &[&Device], ctx: Context) -> Option<Style> {
        let decks = |deck: &u8| usize::from(*deck) < ctx.decks;
        let mixed = self.cables.iter().any(|c| match (&c.from, &c.to) {
            (Source::Deck { deck }, Sink::Mixer { .. }) => decks(deck),
            _ => false,
        });
        let direct = self.cables.iter().any(|c| match (&c.from, &c.to) {
            (Source::Deck { deck }, Sink::Output { device, .. }) => {
                decks(deck) && usable.iter().any(|d| d.key == *device)
            }
            _ => false,
        });
        match (mixed, direct) {
            (true, _) => Some(Style::Software),
            (false, true) => Some(Style::External),
            (false, false) => None,
        }
    }

    /// An external mixer on an interface made for DJs; the software mixer anywhere else: where
    /// Prisme has to mix (a phone, a controller with no mixer of its own), and on the speakers
    /// of a computer.
    fn style_for(&self, home: &Device, ctx: Context) -> Style {
        let driver = self.setup_of(&home.key).driver;
        let outputs = home.outputs(driver);
        if ctx.mobile || home.all_in_one() || !home.dj_interface(driver) || outputs < EXTERNAL_MIXER_OUTPUTS {
            Style::Software
        } else {
            Style::External
        }
    }

    /// Fills what the roles lack on `home`, the decks heard as `style` says.
    fn lay(&mut self, style: Style, home: &Device, usable: &[&Device], ctx: Context) {
        let driver = self.setup_of(&home.key).driver;
        let outputs = home.outputs(driver);
        let present = |key: &crate::device::DeviceKey| usable.iter().any(|d| d.key == *key);
        let on_home = |pair: usize| Sink::Output { device: home.key.clone(), span: Span::pair(pair as u16) };
        let fits = |pair: usize| 2 * pair + 2 <= outputs;
        for deck in 0..ctx.decks {
            let index = deck as u8;
            let routed = self.cables.iter().any(|c| match (&c.from, &c.to) {
                (Source::Deck { deck }, Sink::Mixer { .. }) => *deck == index,
                (Source::Deck { deck }, Sink::Output { device, .. }) => *deck == index && present(device),
                _ => false,
            });
            if routed || self.is_unwired(Role::Deck { deck: index }) {
                continue;
            }
            let pair = layered_pair(deck, ctx.decks, outputs);
            let sink = if style == Style::External && fits(pair) {
                on_home(pair)
            } else {
                Sink::Mixer { deck: index }
            };
            let _ = self.connect(Source::Deck { deck: index }, sink, ctx.decks);
        }
        let mixed = self.cables.iter().any(|c| {
            matches!((&c.from, &c.to), (Source::Deck { deck }, Sink::Mixer { .. }) if usize::from(*deck) < ctx.decks)
        });
        let has = |this: &Self, from: Source| {
            this.cables
                .iter()
                .any(|c| c.from == from && matches!(&c.to, Sink::Output { device, .. } if present(device)))
        };
        if mixed && !self.is_unwired(Role::Master) && !has(self, Source::Master) && fits(0) {
            let _ = self.connect(Source::Master, on_home(0), ctx.decks);
        }
        if !self.is_unwired(Role::Headphones) && !has(self, Source::Headphones) {
            let pair = if mixed {
                home.dj_interface(driver).then_some(1)
            } else {
                let last = layered_pair(ctx.decks - 1, ctx.decks, outputs);
                (home.driver(driver).is_some_and(|d| d.backend == Backend::Asio)).then_some(last + 1)
            };
            if let Some(pair) = pair.filter(|&pair| fits(pair)) {
                let _ = self.connect(Source::Headphones, on_home(pair), ctx.decks);
            }
        }
        if home.dj_interface(driver) && !home.all_in_one() {
            self.lay_turntables(home, ctx);
        }
        let recorded = self.cables.iter().any(|c| c.to == Sink::Record);
        if !recorded && !self.is_unwired(Role::Record) {
            let _ = self.connect(Source::Master, Sink::Record, ctx.decks);
        }
    }

    /// Puts the turntable of each deck that has none on the inputs of `home`, the ones the DJ cut
    /// left alone: an interface made for DJs is there for the records.
    fn lay_turntables(&mut self, home: &Device, ctx: Context) {
        let inputs = home.inputs(self.setup_of(&home.key).driver);
        for deck in 0..ctx.decks {
            let index = deck as u8;
            let pair = layered_pair(deck, ctx.decks, inputs);
            let taken = self.cables.iter().any(|c| c.to == Sink::Turntable { deck: index });
            if taken || self.is_unwired(Role::Turntable { deck: index }) || 2 * pair + 2 > inputs {
                continue;
            }
            let from = Source::Input { device: home.key.clone(), span: Span::pair(pair as u16) };
            let _ = self.connect(from, Sink::Turntable { deck: index }, ctx.decks);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device::testing::{card, controller, driver};
    use crate::device::DeviceKey;
    use crate::ports::Cable;

    const TWO: Context = Context { decks: 2, mobile: false };
    const FOUR: Context = Context { decks: 4, mobile: false };

    fn key(name: &str) -> DeviceKey {
        DeviceKey::new(name)
    }

    fn out(device: &str, pair: u16) -> Sink {
        Sink::Output { device: key(device), span: Span::pair(pair) }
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

    #[test]
    fn a_controller_with_no_mixer_of_its_own_gets_the_software_mixer_on_its_card() {
        let rig = wired(&[controller("DDJ-FLX4", 4, true)], TWO);
        assert!(mixed(&rig, 0) && mixed(&rig, 1));
        assert!(has(&rig, Source::Master, out("DDJ-FLX4", 0)));
        assert!(has(&rig, Source::Headphones, out("DDJ-FLX4", 1)));
        assert!(has(&rig, Source::Master, Sink::Record));
        assert_eq!(rig.cables.len(), 5);
    }

    #[test]
    fn a_dj_interface_gets_an_external_mixer_a_pair_for_each_deck() {
        let rig = wired(&[card("UMC404HD", 4, 4)], TWO);
        assert!(has(&rig, Source::Deck { deck: 0 }, out("UMC404HD", 0)));
        assert!(has(&rig, Source::Deck { deck: 1 }, out("UMC404HD", 1)));
        assert!(rig.cables_from(&Source::Headphones).next().is_none(), "both pairs go to the mixer");
        assert!(!mixed(&rig, 0));
        assert_eq!(rig.cables_from(&Source::Master).filter(|c| c.to != Sink::Record).count(), 0);
    }

    #[test]
    fn an_asio_interface_with_more_outputs_has_its_headphones_after_the_decks() {
        let mut device = card("Big", 10, 10);
        device.drivers = vec![driver(Backend::Asio, 10, 10)];
        let rig = wired(&[device], TWO);
        assert!(has(&rig, Source::Headphones, out("Big", 2)), "the preview on 5-6");
        let mut device = card("Big", 10, 10);
        device.drivers = vec![driver(Backend::Asio, 10, 10)];
        let rig = wired(&[device], FOUR);
        assert!(has(&rig, Source::Headphones, out("Big", 4)), "after the four decks' pairs");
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
    fn an_interface_made_for_djs_has_the_turntables_on_its_inputs_unless_the_dj_cut_them() {
        let umc = card("UMC404HD", 4, 4);
        let mut rig = wired(std::slice::from_ref(&umc), FOUR);
        let input = |pair| Source::Input { device: key("UMC404HD"), span: Span::pair(pair) };
        let wired_to =
            |rig: &Rig, deck: u8| rig.cables_to(&Sink::Turntable { deck }).next().map(|c| c.from.clone());
        assert_eq!(
            [0, 1, 2, 3].map(|d| wired_to(&rig, d)),
            [Some(input(0)), Some(input(1)), Some(input(0)), Some(input(1))],
            "C over A, D over B"
        );
        rig.disconnect(&input(1), &Sink::Turntable { deck: 1 });
        rig.autowire(std::slice::from_ref(&umc), FOUR);
        assert_eq!(wired_to(&rig, 1), None, "cut: not laid again");
        assert_eq!(wired_to(&rig, 0), Some(input(0)));
        rig.connect(Source::Simulated, Sink::Turntable { deck: 0 }, 4).unwrap();
        rig.autowire(std::slice::from_ref(&umc), FOUR);
        assert_eq!(wired_to(&rig, 0), Some(Source::Simulated), "a turntable already there is left");
    }

    #[test]
    fn a_controller_and_the_speakers_have_no_turntables_by_themselves() {
        let rig = wired(&[controller("DDJ-FLX4", 4, true), card("Speakers", 2, 2)], TWO);
        assert!(!rig.cables.iter().any(|c| matches!(c.to, Sink::Turntable { .. })));
        let rig = wired(&[card("Speakers", 2, 2)], TWO);
        assert!(!rig.cables.iter().any(|c| matches!(c.to, Sink::Turntable { .. })));
    }

    #[test]
    fn a_phone_mixes_itself_even_with_an_interface() {
        let phone = Context { decks: 2, mobile: true };
        let rig = wired(&[card("UMC404HD", 4, 4)], phone);
        assert!(mixed(&rig, 0) && mixed(&rig, 1));
        assert!(has(&rig, Source::Headphones, out("UMC404HD", 1)));
    }

    #[test]
    fn four_decks_on_four_outputs_share_the_pairs_of_the_first_two() {
        let rig = wired(&[card("UMC404HD", 4, 4)], FOUR);
        let pairs: Vec<Option<u16>> = (0..4u8)
            .map(|deck| {
                rig.cables.iter().find_map(|c| match (&c.from, &c.to) {
                    (Source::Deck { deck: d }, Sink::Output { span, .. }) if *d == deck => {
                        Some(span.first / 2)
                    }
                    _ => None,
                })
            })
            .collect();
        assert_eq!(pairs, [Some(0), Some(1), Some(0), Some(1)]);
    }

    #[test]
    fn the_card_already_wired_for_the_turntables_is_the_one_sound_goes_to() {
        let umc = card("UMC404HD", 4, 4);
        let speakers = Device { is_default: true, ..card("Speakers", 2, 0) };
        let mut rig = Rig::default();
        rig.turntables_on(&umc, TWO);
        rig.autowire(&[speakers.clone(), umc.clone()], TWO);
        assert!(has(&rig, Source::Deck { deck: 0 }, out("UMC404HD", 0)));
        assert!(rig.cables.iter().all(|c| c.device() != Some(&key("Speakers"))));
        let alone = wired(&[speakers.clone(), umc], TWO);
        assert!(has(&alone, Source::Deck { deck: 0 }, out("UMC404HD", 0)), "an interface beats the default");
        let _ = speakers;
    }

    #[test]
    fn a_controller_with_no_mixer_beats_an_interface() {
        let rig = wired(&[card("UMC404HD", 4, 4), controller("DDJ-FLX4", 4, true)], TWO);
        assert!(has(&rig, Source::Master, out("DDJ-FLX4", 0)));
        assert!(mixed(&rig, 0));
    }

    #[test]
    fn nothing_the_dj_cabled_is_moved_or_laid_again() {
        let flx4 = controller("DDJ-FLX4", 4, true);
        let mut rig = wired(std::slice::from_ref(&flx4), TWO);
        rig.disconnect(&Source::Headphones, &out("DDJ-FLX4", 1));
        rig.connect(Source::Master, out("DDJ-FLX4", 1), 2).unwrap();
        let before = rig.cables.clone();
        assert!(!rig.autowire(std::slice::from_ref(&flx4), TWO), "no change at all");
        assert_eq!(rig.cables, before);
        assert!(rig.is_unwired(Role::Headphones));
    }

    #[test]
    fn it_lays_the_same_wiring_again_and_again() {
        let devices = [card("UMC404HD", 4, 4), controller("DDJ-FLX4", 4, true)];
        let mut rig = Rig::default();
        assert!(rig.autowire(&devices, TWO));
        assert!(!rig.autowire(&devices, TWO));
    }

    #[test]
    fn a_device_plugged_in_after_the_one_unplugged_takes_its_role_and_the_old_cables_wait() {
        let umc = card("UMC404HD", 4, 4);
        let flx4 = controller("DDJ-FLX4", 4, true);
        let mut rig = wired(std::slice::from_ref(&umc), TWO);
        assert!(has(&rig, Source::Deck { deck: 0 }, out("UMC404HD", 0)));
        rig.autowire(std::slice::from_ref(&flx4), TWO);
        assert!(has(&rig, Source::Deck { deck: 0 }, out("UMC404HD", 0)), "kept for when it is back");
        assert!(mixed(&rig, 0), "the deck has no route while the UMC is away: it is mixed");
        assert!(has(&rig, Source::Master, out("DDJ-FLX4", 0)));
    }

    #[test]
    fn a_device_declined_is_not_wired() {
        let flx4 = controller("DDJ-FLX4", 4, true);
        let speakers = card("Speakers", 2, 0);
        let mut rig = Rig::default();
        rig.decline(&key("DDJ-FLX4"));
        rig.autowire(&[flx4, speakers], TWO);
        assert!(has(&rig, Source::Master, out("Speakers", 0)));
        assert!(rig.cables.iter().all(|c| c.device() != Some(&key("DDJ-FLX4"))));
    }

    #[test]
    fn nothing_is_wired_without_a_device_with_outputs() {
        let mut rig = Rig::default();
        assert!(!rig.autowire(&[], TWO) || rig.cables.is_empty());
        assert!(rig.cables.is_empty());
        rig.autowire(&[card("Line in", 0, 2)], TWO);
        assert!(rig.cables.is_empty());
    }

    #[test]
    fn the_style_is_changed_by_laying_the_table_again() {
        let mut umc = card("UMC404HD", 6, 4);
        umc.drivers = vec![driver(Backend::Asio, 6, 4)];
        let mut rig = wired(std::slice::from_ref(&umc), TWO);
        assert!(!mixed(&rig, 0));
        rig.set_style(Style::Software, std::slice::from_ref(&umc), TWO);
        assert!(mixed(&rig, 0) && mixed(&rig, 1));
        assert!(has(&rig, Source::Master, out("UMC404HD", 0)));
        assert!(rig
            .cables
            .iter()
            .all(|c| !matches!((&c.from, &c.to), (Source::Deck { .. }, Sink::Output { .. }))));
        rig.set_style(Style::External, std::slice::from_ref(&umc), TWO);
        assert!(!mixed(&rig, 0));
        assert!(has(&rig, Source::Deck { deck: 1 }, out("UMC404HD", 1)));
        assert_eq!(rig.cables_from(&Source::Master).filter(|c| c.to != Sink::Record).count(), 0);
    }

    #[test]
    fn the_turntables_go_on_the_card_the_sound_plays_on_if_it_has_inputs_else_the_one_with_most() {
        let umc = card("UMC404HD", 4, 4);
        let big = card("Big", 8, 8);
        let speakers = card("Speakers", 2, 0);
        let devices = [speakers.clone(), umc.clone(), big.clone()];
        let mut rig = Rig::default();
        assert_eq!(rig.turntable_device(&devices).map(|d| d.name.as_str()), Some("Big"));
        rig.autowire(std::slice::from_ref(&umc), TWO);
        assert_eq!(rig.turntable_device(&devices).map(|d| d.name.as_str()), Some("UMC404HD"));
        let mut only_out = Rig::default();
        only_out.autowire(std::slice::from_ref(&speakers), TWO);
        assert_eq!(only_out.turntable_device(&devices).map(|d| d.name.as_str()), Some("Big"));
        assert_eq!(only_out.turntable_device(&[speakers]).map(|d| d.name.as_str()), None);
    }

    #[test]
    fn the_turntables_go_on_the_inputs_of_a_device() {
        let umc = card("UMC404HD", 4, 4);
        let mut rig = Rig::default();
        assert!(rig.turntables_on(&umc, FOUR));
        let on = |deck: u8| rig.cables_to(&Sink::Turntable { deck }).next().map(|c| c.from.clone());
        let input = |pair| Some(Source::Input { device: key("UMC404HD"), span: Span::pair(pair) });
        assert_eq!([0, 1, 2, 3].map(on), [input(0), input(1), input(0), input(1)], "C over A, D over B");
        let mut big = Rig::default();
        big.turntables_on(&card("Big", 8, 8), FOUR);
        let pairs: Vec<u16> = (0..4u8)
            .filter_map(|deck| match big.cables_to(&Sink::Turntable { deck }).next()?.from {
                Source::Input { span, .. } => Some(span.first / 2),
                _ => None,
            })
            .collect();
        assert_eq!(pairs, [0, 1, 2, 3]);
        assert!(!Rig::default().turntables_on(&card("Speakers", 2, 0), TWO), "no inputs");
    }

    #[test]
    fn a_device_adopted_takes_the_table_the_way_it_suits_it() {
        let umc = card("UMC404HD", 4, 4);
        let flx4 = controller("DDJ-FLX4", 4, true);
        let devices = [umc.clone(), flx4.clone()];
        let mut rig = Rig::default();
        rig.autowire(std::slice::from_ref(&umc), TWO);
        assert!(!mixed(&rig, 0));
        rig.adopt(&flx4, &devices, TWO);
        assert!(mixed(&rig, 0) && has(&rig, Source::Master, out("DDJ-FLX4", 0)));
        assert!(
            rig.cables
                .iter()
                .filter(|c| c.device() == Some(&key("UMC404HD")))
                .all(|c| matches!(c.to, Sink::Turntable { .. })),
            "the table's cables left it, the turntables stay on its inputs"
        );
        rig.adopt(&umc, &devices, TWO);
        assert!(has(&rig, Source::Deck { deck: 1 }, out("UMC404HD", 1)) && !mixed(&rig, 1));
    }

    #[test]
    fn a_device_nothing_goes_to_is_suggested_if_it_is_made_for_it() {
        let umc = card("UMC404HD", 4, 4);
        let flx4 = controller("DDJ-FLX4", 4, true);
        let speakers = card("Speakers", 2, 0);
        let hdmi = card("HDMI", 8, 0);
        let devices = [umc.clone(), flx4.clone(), speakers.clone(), hdmi];
        let mut rig = Rig::default();
        rig.autowire(std::slice::from_ref(&speakers), TWO);
        let names = |rig: &Rig| rig.suggested(&devices).iter().map(|d| d.name.clone()).collect::<Vec<_>>();
        assert_eq!(names(&rig), ["UMC404HD", "DDJ-FLX4"], "not the speakers in use, not a surround");
        rig.adopt(&flx4, &devices, TWO);
        assert_eq!(names(&rig), ["UMC404HD"]);
        rig.decline(&key("UMC404HD"));
        assert!(names(&rig).is_empty());
    }
}

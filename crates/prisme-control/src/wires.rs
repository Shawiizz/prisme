//! What a controller is wired to: the keys of each of its decks drive the deck its cable goes to,
//! those of no deck drive Prisme if theirs is laid, and the others nothing. One with several cables
//! drives each of their decks, and shows the first.

use crate::id::{SourceId, TargetId};
use crate::mapping::{Chord, Hold, ProfileControl};
use crate::model::{Meter, Model, Output, ProfileLight};
use crate::source::Source;
use crate::target::{LibraryAction, MixerAction, Target, UnitAction, UnitOn, MAX_DECKS};

/// What a controller is wired to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Wires {
    /// The deck each of its own drives, by their places (0 for its first): the first of them, which
    /// it shows.
    pub decks: [Option<usize>; MAX_DECKS],
    /// The decks driven along with each of Prisme's, whose own it is told as.
    along: [[bool; MAX_DECKS]; MAX_DECKS],
    /// What it has for no deck drives Prisme.
    pub mixer: bool,
    /// What plays on its own sound card.
    pub plays: Plays,
}

/// What plays on a controller's own sound card.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Plays {
    pub master: bool,
    pub headphones: bool,
}

impl Wires {
    /// Every deck of its own on the one of the same place, and the rest on Prisme.
    pub const STRAIGHT: Self = Self {
        decks: [Some(0), Some(1), Some(2), Some(3)],
        along: [[false; MAX_DECKS]; MAX_DECKS],
        mixer: true,
        plays: Plays { master: false, headphones: false },
    };

    /// Each of its own decks on those `driven` gives it, by their places.
    pub fn new(driven: impl IntoIterator<Item = (usize, usize)>, mixer: bool) -> Self {
        let mut wires = Self { mixer, ..Self::default() };
        for (own, deck) in driven {
            let Some(first) = wires.decks.get_mut(own).filter(|_| deck < MAX_DECKS) else { continue };
            match *first {
                None => *first = Some(deck),
                Some(first) => wires.along[first][deck] = first != deck,
            }
        }
        wires
    }

    /// Whether the controller itself sets the level or the mix `target` sets, of what plays on its
    /// own sound card.
    fn set_in_unit(&self, target: &Target) -> bool {
        match target {
            Target::Mixer(MixerAction::Main) => self.plays.master,
            Target::Mixer(MixerAction::CueMix | MixerAction::Headphones) => self.plays.headphones,
            _ => false,
        }
    }

    /// What `target`, driven through the wires, drives along with it: the same on each other deck its
    /// own is cabled to.
    pub fn along(&self, target: &Target) -> impl Iterator<Item = Target> + '_ {
        let deck = target.driven_deck().map(|deck| (target.clone(), self.along[deck]));
        deck.into_iter().flat_map(|(target, along)| {
            (0..MAX_DECKS).filter(move |&d| along[d]).filter_map(move |d| target.on(|_| Some(d)))
        })
    }

    /// Whether a deck of its own drives several.
    pub fn drive_several(&self) -> bool {
        self.along.iter().flatten().any(|&along| along)
    }

    /// The deck its own deck `own` drives.
    pub fn deck(&self, own: usize) -> Option<usize> {
        self.decks.get(own).copied().flatten()
    }

    /// What `target` drives through the wires; a shift or a mode is the controller's own.
    fn target(&self, target: &Target) -> Option<Target> {
        match target {
            Target::Shift(_) | Target::Mode { .. } => Some(target.clone()),
            _ if target.driven_deck().is_some() => target.on(|own| self.deck(own)),
            _ => self.mixer.then(|| target.clone()),
        }
    }

    /// The id of what `id` drives through the wires. One Prisme does not know drives nothing.
    fn id(&self, id: &TargetId) -> Option<TargetId> {
        let Some(target) = id.target() else { return Some(id.clone()) };
        let wired = self.target(target)?;
        Some(if wired == *target { id.clone() } else { wired.into() })
    }

    fn control(&self, control: &ProfileControl) -> Option<ProfileControl> {
        if control.in_unit && control.target.target().is_some_and(|target| self.set_in_unit(target)) {
            return None;
        }
        let one = |id: &Option<TargetId>| id.as_ref().and_then(|id| self.id(id));
        let hold = |hold: &Option<Hold>| {
            hold.as_ref().and_then(|h| Some(Hold { target: self.id(&h.target)?, ..h.clone() }))
        };
        let chord = |chord: &Chord| Some(Chord { target: self.id(&chord.target)?, ..chord.clone() });
        Some(ProfileControl {
            target: self.id(&control.target)?,
            also: control.also.iter().filter_map(|id| self.id(id)).collect(),
            hold: hold(&control.hold),
            double: hold(&control.double),
            chord: control.chord.as_ref().and_then(chord),
            alone: one(&control.alone),
            down: one(&control.down),
            ..control.clone()
        })
    }

    fn light(&self, light: &ProfileLight) -> Option<ProfileLight> {
        Some(ProfileLight { target: self.id(&light.target)?, ..light.clone() })
    }

    fn meter(&self, meter: &Meter) -> Option<Meter> {
        let source = match meter.source.strip_prefix("deck").and_then(|n| n.parse::<usize>().ok()) {
            Some(own) => format!("deck{}", self.deck(own.checked_sub(1)?)? + 1),
            None => self.mixer.then(|| meter.source.clone())?,
        };
        Some(Meter { source, ..meter.clone() })
    }

    fn output(&self, output: &Output) -> Option<Output> {
        let source = match output.source.named() {
            Some(Source::Measured(own, measure)) => Source::Measured(self.deck(*own)?, *measure),
            Some(Source::Position(target)) => Source::Position(self.target(target)?),
            None => return Some(output.clone()),
        };
        Some(Output { source: SourceId::from(source.to_string()), ..output.clone() })
    }
}

impl Target {
    /// The deck a controller drives by it: the one it acts on, or the one it puts the unit on.
    fn driven_deck(&self) -> Option<usize> {
        match self {
            Target::Unit(UnitAction::On(UnitOn::Deck(deck), _)) => Some(*deck),
            _ => self.deck(),
        }
    }

    /// The same on the deck `to` gives for its own; as it is if it is no deck's.
    fn on(&self, to: impl Fn(usize) -> Option<usize>) -> Option<Target> {
        Some(match self {
            Target::Deck(deck, action) => Target::Deck(to(*deck)?, *action),
            Target::Library(LibraryAction::Load(deck)) => Target::Library(LibraryAction::Load(to(*deck)?)),
            Target::Library(LibraryAction::LoadPlay(deck)) => {
                Target::Library(LibraryAction::LoadPlay(to(*deck)?))
            }
            Target::Library(LibraryAction::Double(deck)) => {
                Target::Library(LibraryAction::Double(to(*deck)?))
            }
            Target::Unit(UnitAction::On(UnitOn::Deck(deck), turn)) => {
                Target::Unit(UnitAction::On(UnitOn::Deck(to(*deck)?), *turn))
            }
            other => other.clone(),
        })
    }
}

impl Model {
    /// The model as its controller is wired: what is wired to nothing drives and shows nothing.
    pub fn wired(&self, wires: &Wires) -> Self {
        if *wires == Wires::STRAIGHT {
            return self.clone();
        }
        Self {
            controls: self.controls.iter().filter_map(|c| wires.control(c)).collect(),
            lights: self.lights.iter().filter_map(|l| wires.light(l)).collect(),
            meters: self.meters.iter().filter_map(|m| wires.meter(m)).collect(),
            outputs: self.outputs.iter().filter_map(|o| wires.output(o)).collect(),
            ..self.clone()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::light::LightValues;
    use crate::message::Control;
    use crate::model::{testing, MeterOn};
    use std::collections::BTreeMap;

    fn left_on_c() -> Wires {
        Wires::new([(0, 2)], false)
    }

    fn control(note: u8, target: &str) -> ProfileControl {
        ProfileControl { control: Control::note(0, note), target: target.into(), ..Default::default() }
    }

    fn model() -> Model {
        let meter = |source: &str| Meter {
            source: source.into(),
            on: MeterOn::Leds { leds: Vec::new() },
            curve: 1.0,
            vu: false,
            when: Vec::new(),
        };
        let light = |target: &str| ProfileLight {
            target: target.into(),
            control: Control::note(1, 0),
            when: Vec::new(),
            palette: BTreeMap::new(),
            values: LightValues::default(),
        };
        let output = |source: &str| Output {
            source: source.into(),
            control: Control::control_change(0, 0),
            min: 0,
            max: 127,
            when: Vec::new(),
        };
        let play = ProfileControl {
            hold: Some(Hold { ms: 500, target: "deck1.cue".into() }),
            chord: Some(Chord { with: Control::note(0, 63), target: "mixer.mic.on".into() }),
            also: vec!["deck1.sync.on".into(), "deck2.sync.on".into()],
            ..control(1, "deck1.play")
        };
        let others =
            ["deck2.play", "library.load1", "unit.deck1.on", "mixer.crossfader", "shift", "teleport"];
        let others = others.into_iter().zip(2..).map(|(target, note)| control(note, target));
        Model {
            controls: std::iter::once(play).chain(others).collect(),
            lights: ["deck1.loop", "deck2.loop", "general.quantize"].map(light).into(),
            meters: ["deck1", "deck2", "main"].map(meter).into(),
            outputs: ["deck1.position", "deck2.position", "deck1.volume", "mixer.main"].map(output).into(),
            ..testing::model("", &[], &[])
        }
    }

    fn driven(model: &Model) -> Vec<&str> {
        model.controls.iter().map(|c| c.target.as_str()).collect()
    }

    #[test]
    fn the_keys_of_a_deck_drive_the_one_their_cable_goes_to_and_the_others_nothing() {
        let wired = model().wired(&left_on_c());
        assert_eq!(driven(&wired), ["deck3.play", "library.load3", "unit.deck3.on", "shift", "teleport"]);
        let play = &wired.controls[0];
        assert_eq!(play.hold.as_ref().unwrap().target, "deck3.cue");
        assert_eq!(play.also, ["deck3.sync.on"]);
        assert!(play.chord.is_none(), "the microphone is of no deck");
    }

    #[test]
    fn what_a_controller_shows_follows_its_cables_too() {
        let wired = model().wired(&left_on_c());
        assert_eq!(wired.lights.iter().map(|l| l.target.as_str()).collect::<Vec<_>>(), ["deck3.loop"]);
        assert_eq!(wired.meters.iter().map(|m| m.source.as_str()).collect::<Vec<_>>(), ["deck3"]);
        let shown: Vec<_> = wired.outputs.iter().map(|o| o.source.as_str()).collect();
        assert_eq!(shown, ["deck3.position", "deck3.volume"]);
    }

    #[test]
    fn what_is_of_no_deck_has_a_cable_of_its_own() {
        let mixer = model().wired(&Wires { mixer: true, ..Wires::default() });
        assert_eq!(driven(&mixer), ["mixer.crossfader", "shift", "teleport"]);
        assert_eq!((mixer.lights.len(), mixer.meters.len(), mixer.outputs.len()), (1, 1, 1));
        assert_eq!(driven(&model().wired(&Wires::default())), ["shift", "teleport"]);
    }

    #[test]
    fn a_knob_the_controller_applies_itself_drives_prisme_while_the_sound_plays_elsewhere() {
        let targets = ["mixer.cueMix", "mixer.headphones", "mixer.main"];
        let knob = |target| ProfileControl { in_unit: true, ..control(1, target) };
        let sent = control(2, "mixer.cueMix");
        let controls = targets.map(knob).into_iter().chain([sent]).collect();
        let model = Model { controls, ..testing::model("", &[], &[]) };
        let wires = |master, headphones| Wires { plays: Plays { master, headphones }, ..Wires::STRAIGHT };
        assert_eq!(driven(&model.wired(&wires(false, false))).len(), 4);
        assert_eq!(driven(&model.wired(&wires(true, false)))[..2], targets[..2]);
        assert_eq!(driven(&model.wired(&wires(false, true))), ["mixer.main", "mixer.cueMix"]);
    }

    #[test]
    fn wired_straight_a_controller_is_as_its_profile_says() {
        assert_eq!(model().wired(&Wires::STRAIGHT), model());
        let two = Wires::new([(0, 0), (1, 1)], true);
        assert_eq!(model().wired(&two), model());
    }

    #[test]
    fn a_deck_cabled_to_several_drives_them_all_and_shows_the_first() {
        let wires = Wires::new([(0, 0), (0, 2), (1, 1)], false);
        assert!(wires.drive_several() && !left_on_c().drive_several());
        let wired = model().wired(&wires);
        assert_eq!(
            wired.lights.iter().map(|l| l.target.as_str()).collect::<Vec<_>>(),
            ["deck1.loop", "deck2.loop"]
        );
        let along = |id: &str| {
            let target = TargetId::from(id);
            wires
                .along(target.target().unwrap())
                .map(|t| TargetId::from(t).as_str().to_owned())
                .collect::<Vec<_>>()
        };
        assert_eq!(along("deck1.play"), ["deck3.play"]);
        assert_eq!(along("library.load1"), ["library.load3"]);
        assert_eq!(along("deck2.play"), [""; 0]);
        assert_eq!(along("mixer.crossfader"), [""; 0]);
    }
}

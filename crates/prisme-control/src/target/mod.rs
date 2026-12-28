//! The actions a control drives, by their typed form: what a profile's id (`deck1.play`,
//! `mixer.crossfader`, `deck2.loop.0.5`, `mode.pads.roll`) names, read once.

use serde::{Deserialize, Serialize};
use std::fmt;
use std::hash::{Hash, Hasher};
use std::str::FromStr;

mod parse;

pub(crate) use parse::number;
use parse::numbered;
pub use parse::Unknown;

pub const MAX_DECKS: usize = 4;
pub const HOT_CUES: usize = 16;
pub const SAMPLE_SLOTS: usize = 16;
pub const FX_SLOTS: usize = 3;
/// The knobs of a deck's effect chain.
pub const FX_KNOBS: usize = 3;
pub const ROLLS: usize = 8;
pub const SLICES: usize = 8;
pub const CUTS: usize = 4;

/// How a control drives an action: a key (pressed and let go, held or not), a fader over its
/// travel, an encoder by its steps, or a light that only shows a state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(rename = "ControlKind"))]
pub enum Kind {
    Button,
    Fader,
    Encoder,
    Light,
}

impl fmt::Display for Kind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Kind::Button => "button",
            Kind::Fader => "fader",
            Kind::Encoder => "encoder",
            Kind::Light => "light",
        })
    }
}

/// Where an action is performed: by the application's core, by the interface a controller
/// tells (`ui-action`), or by the reader of the controller's messages itself (its shifts and
/// modes).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Owner {
    Rust,
    Interface,
    Reader,
}

/// Declares an enum whose unit variants are each named by an id and of a kind, the variants
/// that carry a value beside them.
macro_rules! actions {
    (
        $(#[$attr:meta])*
        $name:ident {
            $($kind:ident: $($variant:ident = $id:literal),+;)+
        }
        $({ $($(#[$extra_attr:meta])* $extra:ident($($field:ty),+),)+ })?
    ) => {
        $(#[$attr])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum $name {
            $($($variant,)+)+
            $($($(#[$extra_attr])* $extra($($field),+),)+)?
        }

        impl $name {
            /// Every one named by its id alone, in the order declared.
            pub const NAMED: &[Self] = &[$($(Self::$variant,)+)+];

            /// Its id and its kind, if it is named by its id alone.
            fn name(self) -> Option<(&'static str, Kind)> {
                match self {
                    $($(Self::$variant => Some(($id, Kind::$kind)),)+)+
                    $($(Self::$extra(..) => None,)+)?
                }
            }

            /// Its id if it is named by its id alone, else nothing.
            fn id(self) -> &'static str {
                self.name().map_or("", |(id, _)| id)
            }

            fn named(id: &str) -> Option<Self> {
                match id {
                    $($($id => Some(Self::$variant),)+)+
                    _ => None,
                }
            }
        }
    };
}

/// A switch's action: turned over, or turned on or off whatever it was.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Turn {
    Over,
    On,
    Off,
}

impl Turn {
    pub const ALL: [Turn; 3] = [Turn::Over, Turn::On, Turn::Off];

    /// Whether a switch standing `on` is on once turned.
    pub fn turns(self, on: bool) -> bool {
        match self {
            Turn::Over => !on,
            Turn::On => true,
            Turn::Off => false,
        }
    }

    fn suffix(self) -> &'static str {
        match self {
            Turn::Over => "",
            Turn::On => ".on",
            Turn::Off => ".off",
        }
    }

    /// The switch's id and how `id` turns it.
    fn of(id: &str) -> (&str, Turn) {
        if let Some(switch) = id.strip_suffix(".on") {
            (switch, Turn::On)
        } else if let Some(switch) = id.strip_suffix(".off") {
            (switch, Turn::Off)
        } else {
            (id, Turn::Over)
        }
    }
}

/// So many beats (a jump back below zero), as a profile writes them: `-8`, `0.5`, `+2`.
#[derive(Debug, Clone, Copy)]
pub struct Beats(pub f64);

/// Never NaN: read from digits.
impl PartialEq for Beats {
    fn eq(&self, other: &Self) -> bool {
        self.0.to_bits() == other.0.to_bits()
    }
}

impl Eq for Beats {}

impl Hash for Beats {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.0.to_bits().hash(state);
    }
}

actions! {
    /// What a deck's switch is.
    DeckSwitch {
        Button: Sync = "sync", Slip = "slip", Reverse = "reverse", Repeat = "repeat",
            FaderStart = "faderStart", KeyLock = "keylock", Headphones = "headphones", Mute = "mute",
            Passthrough = "passthrough", Vinyl = "vinyl", JogScratch = "jog.scratch",
            LoopInAdjust = "loop.in.adjust", LoopOutAdjust = "loop.out.adjust",
            FxChain = "fx.chain";
    }
}

actions! {
    /// A part of a separated track: one stem, or the instrumental (all but the vocals).
    StemPart {
        Button: Vocals = "vocals", Instrumental = "instrumental", Drums = "drums", Bass = "bass",
            Melody = "melody";
    }
}

actions! {
    /// Where a track's intro or outro starts or ends.
    CueMark {
        Button: IntroStart = "intro.start", IntroEnd = "intro.end", OutroStart = "outro.start",
            OutroEnd = "outro.end";
    }
}

impl CueMark {
    /// Its place among the marks, in the order declared.
    pub fn index(self) -> usize {
        Self::NAMED.iter().position(|mark| *mark == self).unwrap_or(0)
    }
}

actions! {
    /// A band of a deck's EQ.
    Band {
        Button: Low = "low", Mid = "mid", High = "high";
    }
}

actions! {
    /// A mode of a deck's pads on the screen.
    PadMode {
        Button: Cues = "cues", Loops = "loops", Roll = "roll", Jump = "jump", Slice = "slice",
            Cut = "cut", Fx = "fx", Fx2 = "fx2", Sampler = "sampler";
    }
}

actions! {
    /// A side of the crossfader a deck plays on, or neither.
    Side {
        Button: Left = "left", Center = "center", Right = "right";
    }
}

actions! {
    /// An effect a slot of a deck's chain plays.
    Effect {
        Button: Echo = "echo", PingPong = "pingPong", Reverb = "reverb", Flanger = "flanger",
            Phaser = "phaser", Filter = "filter", Gate = "gate", Bitcrusher = "bitcrusher";
    }
}

impl Effect {
    /// Its place among the effects, in the order declared.
    pub fn index(self) -> usize {
        Self::NAMED.iter().position(|effect| *effect == self).unwrap_or(0)
    }
}

/// Told by their ids, as the profiles and the interface name them (`pingPong`): an effect, a
/// band of the EQ, a side of the crossfader, a part of a separated track. In TypeScript, the
/// union of the ids under `$ts`.
macro_rules! by_id {
    ($($name:ident = $ts:literal),+) => {$(
        impl Serialize for $name {
            fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                serializer.serialize_str(self.id())
            }
        }

        impl<'de> Deserialize<'de> for $name {
            fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                let id = String::deserialize(deserializer)?;
                let named = $name::NAMED.iter().copied().find(|named| named.id() == id);
                named.ok_or_else(|| {
                    serde::de::Error::custom(format!("no {} is named {id}", stringify!($name)))
                })
            }
        }

        #[cfg(feature = "ts")]
        impl ts_rs::TS for $name {
            type WithoutGenerics = Self;
            type OptionInnerType = Self;

            fn name(_: &ts_rs::Config) -> String {
                $ts.to_owned()
            }

            fn inline(_: &ts_rs::Config) -> String {
                let ids: Vec<String> = Self::NAMED.iter().map(|named| format!("\"{}\"", named.id())).collect();
                ids.join(" | ")
            }

            fn decl(cfg: &ts_rs::Config) -> String {
                format!("type {} = {};", $ts, Self::inline(cfg))
            }

            fn decl_concrete(cfg: &ts_rs::Config) -> String {
                Self::decl(cfg)
            }

            fn output_path() -> Option<std::path::PathBuf> {
                Some(concat!($ts, ".ts").into())
            }
        }
    )+};
}

by_id!(Effect = "EffectKind", Band = "Band", Side = "CrossfaderSide", StemPart = "StemPart");

impl Side {
    /// The side of deck `deck` by its letter: A and C on the left, B and D on the right.
    pub fn of_deck(deck: usize) -> Self {
        if deck.is_multiple_of(2) {
            Side::Left
        } else {
            Side::Right
        }
    }
}

actions! {
    /// What a slot of a deck's effect chain does.
    FxAction {
        Button: Next = "next", Previous = "previous", Focus = "focus", Held = "held",
            BeatsHalve = "beats.halve", BeatsDouble = "beats.double";
        Fader: Mix = "mix", Amount = "amount", Param2 = "param2", Period = "period", Kind = "kind";
        Encoder: Beats = "beats";
    }
    {
        Enabled(Turn),
        /// The effect played on while the key is held.
        Effect(Effect),
    }
}

/// What the unit of effects is played on: the master's music, or a deck among those chosen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UnitOn {
    Master,
    Deck(usize),
}

/// What the unit of effects does, its chain played on the mix: a slot of the chain (focused on
/// no knobs: the unit has none), the whole chain on or off, what it is on, or the next or the
/// previous chain saved put on it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UnitAction {
    Fx(usize, FxAction),
    Chain(Turn),
    On(UnitOn, Turn),
    SavedNext,
    SavedPrevious,
}

actions! {
    /// What a deck's sample slot does.
    SampleAction {
        Button: Trigger = "", Stop = "stop", Eject = "eject", Load = "load", Held = "held",
            Smart = "smart", Velocity = "velocity";
    }
}

actions! {
    /// What a deck does.
    DeckAction {
        Button: Play = "play", Pause = "pause", Cue = "cue", Loop = "loop", LoopIn = "loop.in", LoopOut = "loop.out",
            Reloop = "reloop", LoopHalve = "loop.halve", LoopDouble = "loop.double",
            JumpBack = "jump.back", JumpForward = "jump.forward", LoopSize = "loop.size",
            SizeHalve = "size.halve", SizeDouble = "size.double", BendDown = "bend.down",
            BendUp = "bend.up", TempoReset = "tempo.reset", TempoRange = "tempoRange",
            TempoRangePrevious = "tempoRange.previous", KeyUp = "key.up", KeyDown = "key.down",
            KeyReset = "key.reset", Censor = "censor", Brake = "brake", Spinback = "spinback",
            ReverseHeld = "reverse.held", HeadphonesSolo = "headphones.solo", CuePlay = "cue.play",
            CueStop = "cue.stop", CueGoto = "cue.goto", CueSet = "cue.set", Start = "start",
            StartPlay = "start.play", StartKeep = "start.keep", End = "end", Eject = "eject",
            SyncOnce = "sync.once", SyncLeader = "sync.leader", SearchBack = "search.back",
            SearchForward = "search.forward", TempoUp = "tempo.up", TempoDown = "tempo.down",
            TempoUpCoarse = "tempo.up.coarse", TempoDownCoarse = "tempo.down.coarse",
            BendDownSmall = "bend.down.small", BendUpSmall = "bend.up.small", PushSlower = "push.slower",
            PushFaster = "push.faster", KeySync = "key.sync",
            LoopClear = "loop.clear", ReloopStop = "reloop.stop", LoopInGoto = "loop.in.goto",
            LoopOutGoto = "loop.out.goto", LoopMoveBack = "loop.move.back",
            LoopMoveForward = "loop.move.forward", LoopInMoveBack = "loop.in.move.back",
            LoopInMoveForward = "loop.in.move.forward", LoopOutMoveBack = "loop.out.move.back",
            LoopOutMoveForward = "loop.out.move.forward", GridHere = "grid.here", GridBar = "grid.bar",
            GridPin = "grid.pin", GridUnpin = "grid.unpin",
            GridEarlier = "grid.earlier", GridLater = "grid.later", GridFaster = "grid.faster",
            GridSlower = "grid.slower", Tap = "tap", SlipHeld = "slip.held",
            FilterToggle = "filter.toggle", FxPart = "fx.part", FxSavedNext = "fx.saved.next",
            FxSavedPrevious = "fx.saved.previous", JogTouch = "jog.touch",
            VinylAbsolute = "vinyl.absolute", VinylRelative = "vinyl.relative",
            VinylNext = "vinyl.next";
        Fader: Pitch = "pitch", Volume = "volume", Trim = "trim", Filter = "filter",
            Position = "position", Key = "key", SamplerGain = "sampler.gain", FxSuper = "fx.super";
        Encoder: Jog = "jog", JogHeld = "jog.held", JogSearch = "jog.search", Size = "size", Tempo = "tempo",
            LoopMove = "loop.move", LoopInMove = "loop.in.move", LoopOutMove = "loop.out.move",
            GridMove = "grid.move";
        Light: Beat = "beat", Clip = "clip", Ending = "ending", TempoZero = "tempo.zero",
            TempoSlower = "tempo.slower", TempoFaster = "tempo.faster", Phase = "phase",
            PhaseAhead = "phase.ahead", PhaseBehind = "phase.behind", LoopAny = "loop.any";
    }
    {
        Switch(DeckSwitch, Turn),
        HotCue(usize),
        HotCueDelete(usize),
        /// Set where the track is, or gone to once set.
        Mark(CueMark),
        MarkDelete(CueMark),
        Sample(usize, SampleAction),
        /// A roll of the length of its place among the rolls.
        Roll(usize),
        Slice(usize),
        Cut(usize),
        /// The effect of its place among those of the pads.
        PadFx(usize),
        Fx(usize, FxAction),
        FxKnob(usize),
        Stem(StemPart),
        StemLevel(StemPart),
        Eq(Band),
        EqKill(Band),
        /// The band killed, or back.
        EqKillToggle(Band),
        CrossfaderSide(Side),
        /// The screen shows the deck's pads in that mode.
        Pads(PadMode),
        JumpBeats(Beats),
        LoopBeats(Beats),
        RollBeats(Beats),
        /// The key moved so many semitones.
        KeyTo(i32),
    }
}

actions! {
    /// What a mixer switch is.
    MixerSwitch {
        Button: HeadphonesSplit = "mixer.headphones.split", Talkover = "mixer.talkover",
            CrossfaderReverse = "mixer.crossfader.reverse";
    }
}

actions! {
    /// What the mixer does, the samplers' level and the master's clip light among it.
    MixerAction {
        Button: MicOn = "mixer.mic.on", MicCue = "mixer.mic.cue", AuxOn = "mixer.aux.on",
            AuxCue = "mixer.aux.cue", CrossfaderCurveNext = "mixer.crossfaderCurve.next",
            CrossfaderCurveSmooth = "mixer.crossfaderCurve.smooth",
            CrossfaderCurveSharp = "mixer.crossfaderCurve.sharp";
        Fader: Crossfader = "mixer.crossfader", CueMix = "mixer.cueMix", Balance = "mixer.balance",
            Booth = "mixer.booth", Mic = "mixer.mic", Aux = "mixer.aux",
            Headphones = "mixer.headphones", Main = "mixer.main",
            CrossfaderCurve = "mixer.crossfaderCurve", SamplerGain = "sampler.gain";
        Light: MainClip = "main.clip";
    }
    {
        Switch(MixerSwitch, Turn),
    }
}

actions! {
    /// What the library does.
    LibraryAction {
        Button: Previous = "library.previous", Next = "library.next", LoadFree = "library.load",
            Preview = "library.preview", PreviewStop = "library.preview.stop",
            Remove = "library.remove", Prepare = "library.prepare",
            SelectAll = "library.selectAll", ClearSelection = "library.clearSelection",
            Search = "library.search", Add = "library.add", Undo = "library.undo",
            Redo = "library.redo", Focus = "library.focus",
            ListOpen = "library.list.open",
            ListNext = "library.list.next", ListPrevious = "library.list.previous",
            Go = "library.go", Left = "library.left", Right = "library.right",
            PagePrevious = "library.page.previous", PageNext = "library.page.next",
            SortTitle = "library.sort.title", SortArtist = "library.sort.artist",
            SortBpm = "library.sort.bpm", SortKey = "library.sort.key";
        Encoder: Browse = "library.browse", PreviewSeek = "library.preview.seek",
            Lists = "library.lists";
    }
    {
        /// The track selected loaded on a deck.
        Load(usize),
        LoadPlay(usize),
        /// A deck playing what the deck beside it plays.
        Double(usize),
    }
}

actions! {
    /// What the application does.
    GeneralAction {
        Button: Library = "general.library", View = "general.view",
            Record = "general.record",
            TempoRange = "general.tempoRange", TempoRangePrevious = "general.tempoRange.previous",
            Help = "general.help", Palette = "general.palette", Settings = "general.settings",
            FullScreen = "general.fullscreen", Decks = "general.decks", Assign = "general.assign",
            Close = "general.close", ZoomIn = "general.zoom.in", ZoomOut = "general.zoom.out",
            ZoomReset = "general.zoom.reset";
    }
    {
        Quantize(Turn),
    }
}

actions! {
    /// What the Auto DJ does.
    AutoDjAction {
        Button: Toggle = "autodj.toggle", Fade = "autodj.fade", Skip = "autodj.skip";
    }
}

/// An action a control drives.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Target {
    /// Of a deck, by its place (0 for deck A).
    Deck(usize, DeckAction),
    Mixer(MixerAction),
    /// Of the unit of effects of the software mixer.
    Unit(UnitAction),
    Library(LibraryAction),
    General(GeneralAction),
    AutoDj(AutoDjAction),
    /// A controller's shift, or one named (one per side, say), held: its controls' second
    /// layer.
    Shift(Option<String>),
    /// A group of a controller's controls put in a mode (`mode.<group>.<mode>`).
    Mode {
        group: String,
        mode: String,
    },
}

impl Target {
    pub fn kind(&self) -> Kind {
        match self {
            Target::Deck(_, action) => action.kind(),
            Target::Mixer(action) => action.name().map_or(Kind::Button, |(_, kind)| kind),
            Target::Unit(UnitAction::Fx(_, action)) => action.kind(),
            Target::Unit(_) => Kind::Button,
            Target::Library(action) => action.name().map_or(Kind::Button, |(_, kind)| kind),
            Target::General(_) | Target::AutoDj(_) | Target::Shift(_) | Target::Mode { .. } => Kind::Button,
        }
    }

    /// The deck it acts on: a deck's, or a load's.
    pub fn deck(&self) -> Option<usize> {
        match self {
            Target::Deck(deck, _)
            | Target::Library(
                LibraryAction::Load(deck) | LibraryAction::LoadPlay(deck) | LibraryAction::Double(deck),
            ) => Some(*deck),
            _ => None,
        }
    }

    /// Where it is performed: in the application's core, but the focus of the library's search,
    /// the mode of a deck's pads on the screen and the application's windows (opened, or the one
    /// on top closed), which the interface keeps, and a controller's shifts and modes, which its
    /// reader keeps.
    pub fn owner(&self) -> Owner {
        match self {
            Target::Deck(_, DeckAction::Pads(_))
            | Target::Library(LibraryAction::Search | LibraryAction::Add)
            | Target::General(
                GeneralAction::Help
                | GeneralAction::Palette
                | GeneralAction::Settings
                | GeneralAction::FullScreen
                | GeneralAction::Decks
                | GeneralAction::Assign
                | GeneralAction::Close,
            ) => Owner::Interface,
            Target::Shift(_) | Target::Mode { .. } => Owner::Reader,
            _ => Owner::Rust,
        }
    }

    /// Whether it takes several controls of a controller: a jog wheel sends its top and its
    /// edge apart.
    pub fn takes_several(&self) -> bool {
        matches!(self, Target::Deck(_, DeckAction::Jog | DeckAction::JogHeld | DeckAction::JogSearch))
    }

    fn of_deck(id: &str) -> Option<Self> {
        let rest = id.strip_prefix("deck")?;
        let (deck, action) = rest.split_once('.')?;
        Some(Target::Deck(number(deck, MAX_DECKS)?, action.parse().ok()?))
    }

    fn global(id: &str) -> Option<Self> {
        if let Some(action) = MixerAction::named(id) {
            return Some(Target::Mixer(action));
        }
        if let Some(action) = LibraryAction::named(id) {
            return Some(Target::Library(action));
        }
        if let Some(action) = GeneralAction::named(id) {
            return Some(Target::General(action));
        }
        if let Some(action) = AutoDjAction::named(id) {
            return Some(Target::AutoDj(action));
        }
        let (switch, turn) = Turn::of(id);
        if let Some(switch) = MixerSwitch::named(switch) {
            return Some(Target::Mixer(MixerAction::Switch(switch, turn)));
        }
        if switch == "general.quantize" {
            return Some(Target::General(GeneralAction::Quantize(turn)));
        }
        let load = |prefix| numbered(id, prefix, MAX_DECKS);
        let library = match (load("library.load"), load("library.double")) {
            (Some((deck, None)), _) => LibraryAction::Load(deck),
            (Some((deck, Some("play"))), _) => LibraryAction::LoadPlay(deck),
            (_, Some((deck, None))) => LibraryAction::Double(deck),
            _ => return None,
        };
        Some(Target::Library(library))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_effect_a_band_and_a_side_are_written_by_their_ids() {
        assert_eq!(serde_json::to_string(&Effect::PingPong).unwrap(), r#""pingPong""#);
        for effect in Effect::NAMED {
            let written = serde_json::to_string(effect).unwrap();
            assert_eq!(serde_json::from_str::<Effect>(&written).unwrap(), *effect);
        }
        assert!(serde_json::from_str::<Effect>(r#""wah""#).is_err());
        assert_eq!(serde_json::to_string(&Band::Mid).unwrap(), r#""mid""#);
        assert_eq!(serde_json::from_str::<Side>(r#""center""#).unwrap(), Side::Center);
        assert_eq!([0, 1, 2, 3].map(Side::of_deck), [Side::Left, Side::Right, Side::Left, Side::Right]);
    }
    use std::collections::BTreeSet;

    #[test]
    fn measured_actions_read_their_number() {
        let deck = |action| Some(Target::Deck(0, action));
        let read = |id: &str| id.parse::<Target>().ok();
        assert_eq!(read("deck1.jump.-8"), deck(DeckAction::JumpBeats(Beats(-8.0))));
        assert_eq!(read("deck1.loop.0.5"), deck(DeckAction::LoopBeats(Beats(0.5))));
        assert_eq!(read("deck1.roll.0.0625"), deck(DeckAction::RollBeats(Beats(0.0625))));
        assert_eq!(read("deck1.key.+2"), deck(DeckAction::KeyTo(2)));
        assert_eq!(read("deck1.key.0"), deck(DeckAction::KeyTo(0)));
        assert_eq!(
            read("deck4.sample16.velocity"),
            Some(Target::Deck(3, DeckAction::Sample(15, SampleAction::Velocity)))
        );
        assert_eq!(read("deck1.loop.0.6667").map(|t| t.to_string()).as_deref(), Some("deck1.loop.0.6667"));
        assert_eq!(
            read("deck2.jump.-0.03125").map(|t| t.to_string()).as_deref(),
            Some("deck2.jump.-0.03125")
        );
    }

    #[test]
    fn what_the_ui_refuses_is_unknown() {
        for id in [
            "deck1.jump.0",
            "deck1.loop.-1",
            "deck1.loop.0",
            "deck1.roll.-0.5",
            "deck1.key.1.5",
            "deck1.jump.1e3",
            "deck1.jump.inf",
            "deck1.loop..5",
            "deck1.loop.5.",
            "deck5.play",
            "deck0.play",
            "deck9.jog",
            "deck01.play",
            "deck1.sample17.velocity",
            "deck1.sample0",
            "deck1.sample1.",
            "deck1.hotcue17",
            "deck1.hotcue01",
            "deck1.roll9",
            "deck1.cut5",
            "deck1.padfx0",
            "deck1.padfx33",
            "deck1.fx1",
            "deck1.fx4.mix",
            "deck1.fx.chain.mix",
            "deck1.fx.knob4",
            "unit.fx.focus",
            "unit.fx2.focus",
            "unit.fx.knob1",
            "unit.deck5",
            "unit.deck0.on",
            "unit.master.mix",
            "unit.fx4",
            "unit.",
            "deck1.eq.top",
            "deck1.play.on",
            "library.load5",
            "library.double1.play",
            "mixer.mic.off",
            "general.palette.on",
            "shift.",
            "mode.pads",
            "mode..roll",
            "",
            "deck1.",
        ] {
            assert_eq!(id.parse::<Target>(), Err(Unknown(id.to_owned())), "{id}");
        }
    }

    #[test]
    fn the_unit_of_effects_reads_its_slots_its_chain_and_what_it_is_on() {
        let unit = |id: &str| match id.parse::<Target>() {
            Ok(Target::Unit(action)) => Some(action),
            _ => None,
        };
        assert_eq!(unit("unit.fx2.echo"), Some(UnitAction::Fx(1, FxAction::Effect(Effect::Echo))));
        assert_eq!(unit("unit.fx.on"), Some(UnitAction::Fx(0, FxAction::Enabled(Turn::On))));
        assert_eq!(unit("unit.fx.chain.off"), Some(UnitAction::Chain(Turn::Off)));
        assert_eq!(unit("unit.master"), Some(UnitAction::On(UnitOn::Master, Turn::Over)));
        assert_eq!(unit("unit.deck3.on"), Some(UnitAction::On(UnitOn::Deck(2), Turn::On)));
        assert_eq!(unit("unit.fx.saved.previous"), Some(UnitAction::SavedPrevious));
        for id in ["unit.fx3.mix", "unit.fx.held", "unit.fx.chain", "unit.master.off", "unit.deck4"] {
            assert_eq!(id.parse::<Target>().map(|t| t.to_string()).as_deref(), Ok(id));
        }
        let deck3 = "unit.deck3".parse::<Target>().unwrap();
        assert_eq!((deck3.deck(), deck3.in_use(2), deck3.in_use(4)), (None, false, true));
    }

    #[test]
    fn shifts_and_modes_are_actions_of_their_controller() {
        let read = |id: &str| id.parse::<Target>().unwrap();
        assert_eq!(read("shift.left"), Target::Shift(Some("left".into())));
        let mode = read("mode.pads.hotcue");
        assert_eq!(mode, Target::Mode { group: "pads".into(), mode: "hotcue".into() });
        assert_eq!(mode.to_string(), "mode.pads.hotcue");
    }

    #[test]
    fn only_a_jog_wheel_takes_several_controls_of_a_controller() {
        let several: BTreeSet<String> = Target::all()
            .iter()
            .filter(|t| t.takes_several())
            .map(Target::to_string)
            .filter(|id| id.starts_with("deck2."))
            .collect();
        assert_eq!(several, ["deck2.jog", "deck2.jog.held", "deck2.jog.search"].map(str::to_owned).into());
        assert_eq!("deck3.pitch".parse::<Target>().unwrap().deck(), Some(2));
        assert_eq!("mixer.crossfader".parse::<Target>().unwrap().deck(), None);
        assert_eq!("library.double4".parse::<Target>().unwrap().deck(), Some(3));
    }

    #[test]
    fn the_interface_performs_its_windows_its_pads_and_the_focus_of_its_search_and_nothing_else() {
        let all = Target::all();
        let ui = all.iter().filter(|t| t.owner() == Owner::Interface).map(Target::to_string);
        let (pads, ui): (BTreeSet<String>, BTreeSet<String>) = ui.partition(|id| id.contains(".pads."));
        assert_eq!(pads.len(), MAX_DECKS * PadMode::NAMED.len());
        let windows = [
            "library.search",
            "library.add",
            "general.help",
            "general.palette",
            "general.settings",
            "general.fullscreen",
            "general.decks",
            "general.assign",
            "general.close",
        ];
        assert_eq!("shift".parse::<Target>().map(|t| t.owner()), Ok(Owner::Reader));
        assert_eq!("mode.pads.roll".parse::<Target>().map(|t| t.owner()), Ok(Owner::Reader));
        let expected: BTreeSet<String> = windows.iter().map(|id| id.to_string()).collect();
        assert_eq!(ui, expected);
    }
}

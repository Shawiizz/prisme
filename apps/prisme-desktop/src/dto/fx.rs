//! The decks' effect chains, and the unit of effects of the software mixer.

use prisme_control::{Effect, StemPart};
use prisme_engine::{UnitTo, FX_SLOTS, MAX_DECKS};
use serde::{Deserialize, Serialize};

/// A slot of a chain of effects.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS), ts(rename = "FxSettings"))]
pub struct FxDto {
    pub kind: Effect,
    pub enabled: bool,
    /// Level of the effect, 0..1.
    pub mix: f32,
    /// The effect's main knob, 0..1.
    pub amount: f32,
    /// The effect's second knob (tone, resonance...), 0..1; in the middle, the effect sounds as
    /// it did without one.
    pub param2: f32,
    /// The effect's period in beats.
    pub beats: f32,
}

impl Default for FxDto {
    fn default() -> Self {
        Self {
            kind: Effect::Echo,
            enabled: false,
            mix: 0.5,
            amount: 0.5,
            param2: prisme_engine::PARAM2_DEFAULT,
            beats: 1.0,
        }
    }
}

/// A deck's beat effects, in series.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS), ts(rename = "FxChain"))]
pub struct FxChainDto {
    pub slots: [FxDto; FX_SLOTS],
    /// The whole chain on, each slot then as its own switch says; off, all silent.
    pub enabled: bool,
    /// The part of the track each slot is on, where separated; none: the whole deck.
    pub parts: [Option<StemPart>; FX_SLOTS],
    /// The saved chain put on it last, by its id.
    pub saved: Option<u32>,
}

impl Default for FxChainDto {
    fn default() -> Self {
        Self { slots: Default::default(), enabled: true, parts: [None; FX_SLOTS], saved: None }
    }
}

/// A chain of effects kept under a name, put back on a deck's or the unit's in one go: the
/// effect of each slot, on or off, its knobs and its period. The parts of the track the slots
/// are on stay as they are where it goes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct SavedFxChain {
    pub id: u32,
    pub name: String,
    pub slots: [FxDto; FX_SLOTS],
}

/// A saved chain of effects as the page lists it: the name it is chosen by.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS), ts(rename = "FxChainName"))]
pub struct FxChainName {
    pub id: u32,
    pub name: String,
}

/// The unit of effects of the software mixer: its chain, played on the master's music or on the
/// decks chosen together, after their own effects and faders.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS), ts(rename = "FxUnit"))]
pub struct FxUnitDto {
    pub slots: [FxDto; FX_SLOTS],
    /// The whole chain on, each slot then as its own switch says; off, all silent.
    pub enabled: bool,
    pub master: bool,
    pub decks: [bool; MAX_DECKS],
    /// The saved chain put on it last, by its id.
    pub saved: Option<u32>,
}

impl Default for FxUnitDto {
    fn default() -> Self {
        Self {
            slots: Default::default(),
            enabled: true,
            master: false,
            decks: [false; MAX_DECKS],
            saved: None,
        }
    }
}

impl FxUnitDto {
    /// Neither the master nor any deck plays through it.
    pub fn is_nowhere(&self) -> bool {
        !self.master && !self.decks.contains(&true)
    }

    /// What it is played on, as the engine takes it.
    pub fn to(&self) -> UnitTo {
        UnitTo { master: self.master, decks: self.decks }
    }
}

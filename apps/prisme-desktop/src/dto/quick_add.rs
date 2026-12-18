//! The pop-up that adds tracks to the list shown: where it adds them, what it browses, its rows.

use super::{KeyDto, SourceDto};
use serde::{Deserialize, Serialize};

/// The list the tracks go to.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS), ts(rename = "QuickAddTarget"))]
pub enum QuickAddTargetDto {
    Prepare,
    Crate { id: i64, name: String },
}

/// How a row picked adds to the tracks picked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS), ts(rename = "QuickPick"))]
pub enum QuickPickDto {
    /// The row joins the tracks picked, or leaves them.
    Toggle,
    /// Every row from the last one picked on joins them.
    Range,
}

/// A track of the list browsed, as the pop-up draws it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS), ts(rename = "QuickAddRow"))]
pub struct QuickAddRowDto {
    pub path: String,
    pub title: String,
    pub artist: Option<String>,
    pub bpm: Option<f64>,
    pub key: Option<KeyDto>,
    pub duration_s: f64,
    pub selected: bool,
    /// In the list the tracks go to already.
    pub added: bool,
    /// Its key mixes with the one heard on the deck the tracks are compared with.
    pub fits: bool,
    /// The pitch that brings it to that deck's tempo, in percent, to a tenth.
    pub pitch: Option<f64>,
    /// Whether the tempo fader reaches it.
    pub reachable: bool,
}

/// The pop-up as it is: the list browsed and the rows of the window it asked for.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS), ts(rename = "QuickAdd"))]
pub struct QuickAddDto {
    pub target: QuickAddTargetDto,
    pub source: SourceDto,
    /// What is searched in the whole library; the list browsed when empty.
    pub search: String,
    /// How many rows are shown.
    pub count: usize,
    /// How many tracks are picked, wherever they are listed.
    pub picked: usize,
    /// Moved each time another list is shown or the search changes.
    pub listed: u64,
    pub first: usize,
    pub rows: Vec<QuickAddRowDto>,
}

/// What adding tracks did: how many went into the list, and the pop-up after it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS), ts(rename = "QuickAdded"))]
pub struct QuickAddedDto {
    pub added: usize,
    pub quick_add: QuickAddDto,
}

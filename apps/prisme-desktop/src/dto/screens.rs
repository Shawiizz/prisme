//! The screens plugged in.

use serde::Serialize;

/// A screen plugged in.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS), ts(rename = "Screen"))]
pub struct ScreenDto {
    /// What the system knows the screen itself by, by which it is chosen (see `decks_window`).
    pub id: String,
    /// The system's name of where it is plugged (`\\.\DISPLAY2`).
    pub name: String,
    /// Its place and size on the desktop (physical px).
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    /// The main window is on it.
    pub main: bool,
}

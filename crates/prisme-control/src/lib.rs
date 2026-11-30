//! Controllers, MIDI and HID: what their messages and reports say, and which of the
//! application's actions each control drives.
//!
//! The actions are only names here (`target`): the application performs them. This
//! crate turns a control's messages into a value for its action, and the state of an
//! action back into the message that lights the control. A controller's [`Profile`] maps a
//! known model before anything is learnt on it.

pub mod driver;
pub mod hid;
mod id;
mod label;
mod labels;
mod layout;
mod light;
mod listed;
mod mapping;
mod message;
mod pickup;
mod profile;
mod reader;
mod schema;
mod source;
mod target;

pub use id::{Id, SourceId, TargetId};
pub use label::{Label, Param};
pub use labels::beats_text;
pub use layout::{
    read_profile, Actions, Channel, ChordKey, Entry, Key, Later, Layout, Numbers, Side as LayoutSide,
    DOUBLE_MS, HOLD_MS,
};
pub use light::{light, nearest, LightValue, LightValues, OFF, ON};
pub use listed::{listed_targets, CUT_BEATS, ROLL_BEATS};
pub use mapping::{
    Chord, Encoding, FaderSet, Hold, Mapping, Mappings, Modes, ProfileControl, Shift, Shifts, ShownRoom,
    When, SHIFT,
};
pub use message::{parse, Control, Event, Midi};
pub use pickup::Pickup;
pub use profile::{
    meter_scale, Display, DisplayPart, InitMessage, KeepAlive, LaterMessage, Meter, MeterLed, MeterOn,
    ModeGroup, ModeSelect, Output, Profile, ProfileLight, JOG_STEPS_PER_TURN, PROFILE_FORMAT,
};
pub use reader::{Reader, Seen, StepCarry};
pub use schema::{layout_schema, profile_schema, ListedTarget, LAYOUT_SCHEMA_URL, SCHEMA_URL};
pub use source::{Measure, Source};
pub use target::{
    AutoDjAction, Band, Beats, DeckAction, DeckSwitch, Effect, FxAction, GeneralAction, Kind, LibraryAction,
    MixerAction, MixerSwitch, Owner, SampleAction, Side, StemPart, Target, Turn, Unknown, CUTS, FX_KNOBS,
    FX_SLOTS, HOT_CUES, MAX_DECKS, ROLLS, SAMPLE_SLOTS, SLICES,
};

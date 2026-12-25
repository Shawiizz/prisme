//! How the sound devices and the controllers are wired to the decks.
//!
//! A [`Rig`] is a set of cables the DJ lays, each from what plays or drives ([`Source`]: a deck, a
//! bus of the software mixer, the inputs of a sound card, a part of a controller) to what takes it
//! ([`Sink`]: outputs of a card, a deck, the mixer, a live input, the recording). The devices the
//! system offers ([`Device`]) are the other half: a cable to one that is not plugged in waits for
//! it. Nothing is laid by itself but the usual cables of a controller, once, the first time it is
//! there. [`plan`] reads the cables as the audio needs them: the devices to
//! open, and where each thing plays and comes in.

mod device;
mod plan;
mod ports;
mod rig;
mod usual;

#[cfg(any(test, feature = "testing"))]
pub use device::testing;
pub use device::{Access, Controller, Device, DeviceKey, Driver, Handle, Known, Setup, Side, Stream};
pub use plan::{plan, Endpoint, Plan, Problem, Resolved, Slot, Wiring};
pub use ports::{Cable, ControlPart, Refusal, Sink, Source, Span};
pub use rig::{Position, Rig};
pub use usual::{Cabled, Met};

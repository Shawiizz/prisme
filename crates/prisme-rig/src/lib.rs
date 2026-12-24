//! How the sound cards and the controllers are wired to the decks.
//!
//! A [`Rig`] is a set of cables, each from what plays ([`Source`]: a deck, a bus of the software
//! mixer, the inputs of a sound card) to what takes it ([`Sink`]: outputs of a card, a channel
//! of the mixer, a deck, a live input, the recording). The devices the system offers
//! ([`Device`]) are the other half: a cable to one that is not plugged in waits for it. The wiring
//! is laid by itself ([`Rig::autowire`]), from what the devices are and not from which they are,
//! and the DJ changes whatever they want of it. [`plan`] reads the cables as the audio needs
//! them: the devices to open, and where each thing plays and comes in.

mod auto;
mod device;
mod plan;
mod ports;
mod rig;

pub use auto::{layered_pair, Context, Part, Style};
pub use device::{Controller, ControllerSide, Device, DeviceKey, Driver, Half, Handle, Known, Setup};
pub use plan::{plan, Endpoint, Plan, Problem, Resolved, Slot, Wiring};
pub use ports::{Cable, Refusal, Sink, Source, Span};
pub use rig::{Position, Rig, Role, Shown, Table};

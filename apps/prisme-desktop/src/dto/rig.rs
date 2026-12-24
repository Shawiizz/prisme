//! The schematic of the connections, as the page draws it: nodes with ports, and cables between
//! the ports. The page knows nothing of the devices: what a port is, which can be joined, what is
//! wrong, all come from here, and the page sends back the ends of the cables it changes.

use super::BufferSizeDto;
use prisme_audio_io::Backend;
use prisme_rig::{Cable, Controller, DeviceKey, Known, Part, Position, Problem, Shown, Sink, Source};
use serde::{Deserialize, Serialize};

/// How the decks are heard.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS), ts(rename = "Mixing"))]
pub enum MixingDto {
    /// Every deck through Prisme's mixer.
    Software,
    /// Every deck on outputs of its own, to an external mixer.
    External,
    /// Some of each.
    Both,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS), ts(rename = "NodeKind"))]
pub enum NodeKindDto {
    /// Prisme itself: its decks, its mixer, what it plays and takes.
    Prisme,
    /// A device of the system: a sound card, a controller, both.
    Device,
    /// The turntable Prisme plays itself.
    Simulated,
}

/// Which side of Prisme a node sits on by default: what comes in on the left, what Prisme plays
/// on the right.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS), ts(rename = "NodeColumn"))]
pub enum ColumnDto {
    Left,
    Center,
    Right,
}

/// What the page draws a node with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS), ts(rename = "NodeIcon"))]
pub enum IconDto {
    Prisme,
    /// A controller, with or without its sound card.
    Controller,
    /// A sound card.
    Card,
    /// The computer's or the phone's own sound.
    Computer,
    Record,
}

/// The side of a device a node shows: what comes from it into Prisme on the left, its inputs and
/// what it drives as a controller, its outputs on the right.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS), ts(rename = "DeviceSide"))]
pub enum SideDto {
    Inputs,
    Outputs,
}

/// The device a node is a side of.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS), ts(rename = "NodeDevice"))]
pub struct NodeDeviceDto {
    pub key: DeviceKey,
    pub side: SideDto,
    /// The controller that comes with it, if one does.
    pub controller: Option<Controller>,
    /// The computer's own sound: its node has a name only where that is not of its own card.
    pub computer: bool,
}

/// A part of a controller: a side of its mixer, the mixer itself, or all of it where it is one
/// block.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS), ts(rename = "ControllerPart"))]
pub enum ControllerPartDto {
    Left,
    Centre,
    Right,
    Whole,
}

/// What is plugged into outputs that have no numbers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS), ts(rename = "Jack"))]
pub enum JackDto {
    Speakers,
    Headphones,
    /// The computer's speakers, or the headphones plugged into it.
    Computer,
}

/// The end a port is, and which side of its node it is on: the cables of a source, or of a part
/// of a controller, leave on the right; those of a sink, or of the mixer, arrive on the left.
/// What a controller drives is joined by Prisme itself.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "flow", rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS), ts(rename = "PortEnd"))]
pub enum EndDto {
    Source {
        source: Source,
    },
    Sink {
        sink: Sink,
    },
    Control {
        part: ControllerPartDto,
    },
    /// The mixer, driven by the faders and the knobs of controllers.
    Mixer,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS), ts(rename = "PortState"))]
pub enum PortStateDto {
    /// No cable.
    Free,
    Linked,
    /// A cable that goes nowhere: its other end is away.
    Broken,
}

/// The level a port can show.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS), ts(rename = "PortMeter"))]
pub enum MeterDto {
    Master,
    Deck { deck: usize },
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS), ts(rename = "SchematicPort"))]
pub struct PortDto {
    /// By which the cables name it.
    pub id: String,
    pub end: EndDto,
    /// What is plugged there, for outputs that have no numbers.
    pub jack: Option<JackDto>,
    pub state: PortStateDto,
    pub meter: Option<MeterDto>,
    /// The ports a cable from this one can go to: none for what Prisme joins itself.
    pub targets: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS), ts(rename = "SchematicNode"))]
pub struct NodeDto {
    pub id: String,
    pub kind: NodeKindDto,
    pub name: String,
    pub icon: IconDto,
    pub device: Option<NodeDeviceDto>,
    /// Plugged in: else the node is a ghost, kept for its cables.
    pub present: bool,
    pub column: ColumnDto,
    /// Where the DJ put it, if they did.
    pub position: Option<Position>,
    pub ports: Vec<PortDto>,
}

/// What a cable carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS), ts(rename = "CableKind"))]
pub enum CableKindDto {
    Master,
    Headphones,
    Booth,
    /// What comes into a deck or drives it, or a deck on outputs of its own.
    Deck,
    /// The microphone, the aux line.
    Live,
    Record,
    /// What a controller drives of the mixer.
    Control,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS), ts(rename = "SchematicCable"))]
pub struct CableDto {
    pub id: String,
    /// The port ids at its ends.
    pub from: String,
    pub to: String,
    pub kind: CableKindDto,
    /// Its device is away.
    pub broken: bool,
    /// What is sent back to cut it; none for what a controller drives.
    pub cable: Option<Cable>,
}

/// One of what "Add" offers.
#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS), ts(rename = "SchematicAdd"))]
pub struct AddDto {
    pub item: Shown,
    /// It is on the schematic already.
    pub added: bool,
}

/// The schematic of the connections.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS), ts(rename = "Schematic"))]
pub struct SchematicDto {
    pub nodes: Vec<NodeDto>,
    pub cables: Vec<CableDto>,
    pub add: Vec<AddDto>,
    /// Devices plugged in that the schematic does not show: nothing is cabled to them.
    pub others: Vec<Known>,
    /// What is wrong with the cables: empty when all is well.
    pub problems: Vec<Problem>,
    pub mixing: MixingDto,
    /// An external mixer may be plugged into the device the sound goes to: the DJ says who mixes.
    pub may_mix_outside: bool,
    pub decks: usize,
    /// Devices plugged in that would do better than what is there: the DJ is asked about them.
    pub offers: Vec<OfferDto>,
}

/// A device only its driver knows.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct DriverDevice {
    pub key: DeviceKey,
    pub name: String,
    pub backend: Backend,
}

/// A device plugged in that the DJ is asked about, and what it would do.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(rename = "DeviceOffer"))]
pub struct OfferDto {
    pub key: DeviceKey,
    pub name: String,
    pub part: Part,
}

/// A driver a device can be reached by.
#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS), ts(rename = "DriverChoice"))]
pub struct DriverChoiceDto {
    pub backend: Backend,
    pub outputs: u16,
    pub inputs: u16,
}

/// What the settings of one device offer.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS), ts(rename = "DeviceSettings"))]
pub struct DeviceSettingsDto {
    pub key: DeviceKey,
    pub name: String,
    pub present: bool,
    pub controller: Option<Controller>,
    /// The drivers that reach it.
    pub drivers: Vec<DriverChoiceDto>,
    /// The one chosen, or none for the best.
    pub driver: Option<Backend>,
    /// The one it is opened with, or would be.
    pub in_use: Option<Backend>,
    /// The periods its driver accepts.
    pub buffer_sizes: Vec<BufferSizeDto>,
    /// The period chosen, or none for the driver's own.
    pub buffer_frames: Option<u32>,
    pub sample_rate: u32,
    pub outputs: usize,
    pub inputs: usize,
}

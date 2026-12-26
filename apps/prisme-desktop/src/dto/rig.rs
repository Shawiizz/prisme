//! The schematic of the connections, as the page draws it: nodes with ports, and cables between
//! the ports. The page knows nothing of the devices: what a port is, which can be joined, what is
//! wrong, all come from here, and the page sends back the ends of the cables it changes.

use super::BufferSizeDto;
use prisme_audio_io::Backend;
use prisme_rig::{Cable, Controller, DeviceKey, Driver, Position, Problem, Side, Sink, Source};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS), ts(rename = "NodeKind"))]
pub enum NodeKindDto {
    /// Prisme itself: its decks, its mixer, what it plays and takes.
    Prisme,
    /// A device plugged in: a sound card, a controller, both.
    Device,
    /// What the computer, or the phone, plays on and listens to, its programs' included.
    Computer,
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
    Computer,
    Record,
}

/// The device a node is a side of: what comes from it into Prisme, its inputs and what it drives as
/// a controller, or its outputs.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS), ts(rename = "NodeDevice"))]
pub struct NodeDeviceDto {
    pub key: DeviceKey,
    pub side: Side,
    /// The controller that comes with it, if one does.
    pub controller: Option<Controller>,
    /// That controller has not all its usual cables, which can be laid.
    pub cables: bool,
}

/// What is plugged into channels known by it more than by their numbers: a controller's, a phone's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS), ts(rename = "Jack"))]
pub enum JackDto {
    Speakers,
    Headphones,
    Microphone,
    /// The speaker of a phone, or the headphones plugged into it.
    Phone,
}

/// The end a port is, and which side of its node it is on: the cables of a source leave on the
/// right, those of a sink arrive on the left.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "flow", rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS), ts(rename = "PortEnd"))]
pub enum EndDto {
    Source { source: Source },
    Sink { sink: Sink },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS), ts(rename = "PortState"))]
pub enum PortStateDto {
    /// No cable.
    Free,
    Linked,
    /// A cable that goes nowhere: its device is away, or is not opened.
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
    pub jack: Option<JackDto>,
    /// What the system calls it, where that tells more than the numbers of its channels.
    pub name: Option<String>,
    /// The card, or the program, it is of, among those of the computer.
    pub card: Option<String>,
    /// The device it is of, where its node is of several: its settings are its own.
    pub device: Option<DeviceKey>,
    pub state: PortStateDto,
    pub meter: Option<MeterDto>,
    /// The ports a cable from this one can go to.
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
    /// The DJ added it: theirs to take off.
    pub added: bool,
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
    /// Its device is away, or is not opened.
    pub broken: bool,
    /// What is sent back to cut it.
    pub cable: Cable,
}

/// The schematic of the connections.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS), ts(rename = "Schematic"))]
pub struct SchematicDto {
    pub nodes: Vec<NodeDto>,
    pub cables: Vec<CableDto>,
    /// What is wrong with the cables: empty when all is well.
    pub problems: Vec<Problem>,
    /// Something Prisme plays goes to an output.
    pub heard: bool,
    /// The DJ's own mixer mixes the decks.
    pub mixed_outside: bool,
    pub decks: usize,
}

/// A device only its driver knows.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct DriverDevice {
    pub key: DeviceKey,
    pub name: String,
    pub backend: Backend,
}

/// A driver a device can be reached by.
#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS), ts(rename = "DriverChoice"))]
pub struct DriverChoiceDto {
    pub backend: Backend,
    pub outputs: usize,
    pub inputs: usize,
}

impl DriverChoiceDto {
    pub fn of(driver: &Driver) -> Self {
        let (outputs, inputs) = (driver.channels(Side::Outputs), driver.channels(Side::Inputs));
        Self { backend: driver.backend, outputs, inputs }
    }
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
    /// The drivers it is known to be reached by, its other ones looked for apart (`rig_device_drivers`).
    pub drivers: Vec<DriverChoiceDto>,
    /// The one it is opened with, or would be.
    pub driver: Option<Backend>,
    /// The periods its driver accepts.
    pub buffer_sizes: Vec<BufferSizeDto>,
    /// The period chosen, or none for the driver's own.
    pub buffer_frames: Option<u32>,
    pub sample_rate: u32,
    pub outputs: usize,
    pub inputs: usize,
}

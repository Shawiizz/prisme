//! The drivers of the HID models described by a table: how each is found and written to, its
//! controls by name as fields of its reports, the field lighting each key, and what it is sent.

use super::messages::{self, Messages};
use super::{Driver, Hardware};
use crate::hid::{Field, HidDevice, Led, OutputReport};
use crate::message::Control;

/// Where a field is in its report: `(report, byte, bit, bits, big-endian)`.
pub(crate) type Place = (u8, u16, u8, u8, bool);

/// An output report: its id, its length, and the bytes it always holds by their place.
pub(crate) type Report = (u8, u16, &'static [(u16, u8)]);

/// A HID model.
pub(crate) struct HidModel {
    pub vendor_id: u16,
    pub product_id: u16,
    pub interface: Option<u8>,
    pub usage_page: Option<u16>,
    pub usage: Option<u16>,
    /// The input reports asked of it once it is opened.
    pub inputs: &'static [u8],
    pub outputs: &'static [Report],
    /// Its output reports written again after each report it sends.
    pub rewrite: bool,
    /// A light's value at full.
    pub brightness: u8,
    /// Its controls by name.
    pub controls: &'static [(&'static str, Place)],
    /// The field lighting each key that has a light.
    pub leds: &'static [(Place, Place)],
    /// The values by colour of the lights that have their own, by name.
    pub palettes: &'static [(&'static str, &'static [(&'static str, u8)])],
    pub jog_steps: Option<f64>,
    pub messages: Messages,
}

fn palette(values: &[(&str, u8)]) -> std::collections::BTreeMap<String, u8> {
    values.iter().map(|&(colour, value)| (colour.to_owned(), value)).collect()
}

fn field((report, byte, bit, bits, big_endian): Place) -> Control {
    Control::Hid(Field { report, byte, bit, bits, big_endian })
}

/// What `model` among `models` tells before it opens.
pub(super) fn hardware(models: &'static [(&str, HidModel)], model: &str) -> Option<Hardware> {
    let (_, m) = models.iter().find(|(name, _)| *name == model)?;
    let outputs = m.outputs.iter().map(|&(report, length, bytes)| OutputReport {
        report,
        length,
        bytes: bytes.iter().copied().collect(),
    });
    let hid = HidDevice {
        vendor_id: m.vendor_id,
        product_id: m.product_id,
        interface: m.interface,
        usage_page: m.usage_page,
        usage: m.usage,
        inputs: m.inputs.to_vec(),
        outputs: outputs.collect(),
        rewrite: m.rewrite,
        leds: m.leds.iter().map(|&(key, led)| Led { control: field(key), led: field(led) }).collect(),
        brightness: m.brightness,
    };
    Some(Hardware {
        hid: Some(hid),
        controls: m.controls.iter().map(|&(name, place)| ("", name, vec![field(place)])).collect(),
        palette: palette(m.messages.palette),
        palettes: m
            .palettes
            .iter()
            .filter_map(|&(name, values)| {
                let &(_, place) = m.controls.iter().find(|(n, _)| *n == name)?;
                Some((field(place), palette(values)))
            })
            .collect(),
        jog_steps: m.jog_steps,
        deck_light: None,
    })
}

/// The driver of `model` among `models`: what it is sent.
pub(super) fn driver(models: &'static [(&str, HidModel)], model: &str) -> Option<Box<dyn Driver>> {
    let (_, m) = models.iter().find(|(name, _)| *name == model)?;
    Some(messages::sending(&m.messages))
}

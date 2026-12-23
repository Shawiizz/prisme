//! Playing and recording on several sound cards at once, as a macOS aggregate device does.
//!
//! The engine sees one input and one output whose channels are those of the devices one after
//! the other. The first output device is the main one: its clock calls the engine. The other
//! devices run on clocks of their own, and at rates of their own if need be, joined to it by
//! bridges ([`crate::bridge`]) that convert the sound and follow the difference of the clocks,
//! which costs each of them a cushion of a few periods of delay. A device that is both an output
//! and an input of the main device's driver (ASIO, JACK) is read as it is: it has the main
//! device's clock.

mod aggregate;
mod open;
mod plan;
#[cfg(test)]
mod tests;

use crate::bridge::LinkStats;
use crate::devices::{drivers, same_card, Backend, DeviceKind, DeviceRef};
use crate::stream::{RunningStream, StreamFormat, StreamSettings, StreamStats};
use crate::{AudioCallback, AudioError};
use plan::Route;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use tracing::warn;

pub use plan::{can_open_together, check_settings};

/// A device to open, for its outputs or its inputs.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Endpoint {
    pub backend: Backend,
    /// The device, or `None` for the default one.
    pub device: Option<DeviceRef>,
    /// Requested period in frames (`None` = device default). Not every driver honours it.
    pub buffer_frames: Option<u32>,
}

/// The devices to play on and to record from.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MultiSettings {
    /// The devices to play on. The first is the main device: its clock calls the callback.
    pub outputs: Vec<Endpoint>,
    pub inputs: Vec<Endpoint>,
}

impl From<&StreamSettings> for MultiSettings {
    fn from(settings: &StreamSettings) -> Self {
        let endpoint = |device: Option<DeviceRef>| Endpoint {
            backend: settings.backend,
            device,
            buffer_frames: settings.buffer_frames,
        };
        Self {
            outputs: vec![endpoint(settings.output_device.clone())],
            inputs: settings.input_device.iter().map(|device| endpoint(Some(device.clone()))).collect(),
        }
    }
}

/// Where the channels of a device fall among those of all the devices of its side.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Side {
    /// The first channel of the device in the frames of the callback.
    pub offset: usize,
    pub channels: usize,
}

/// What the devices opened actually run at: one `Side` for each endpoint of the settings, in
/// their order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MultiFormat {
    /// The rate the callback is called at, the main device's. A device beside it may run at
    /// another ([`Link::sample_rate`]).
    pub sample_rate: u32,
    pub outputs: Vec<Side>,
    pub inputs: Vec<Side>,
}

impl MultiFormat {
    /// The channels of all the outputs, as the callback is given them.
    pub fn output_channels(&self) -> usize {
        self.outputs.iter().map(|side| side.channels).sum()
    }

    /// The channels of all the inputs.
    pub fn input_channels(&self) -> usize {
        self.inputs.iter().map(|side| side.channels).sum()
    }

    fn of(format: StreamFormat) -> Self {
        let side = |channels| Side { offset: 0, channels };
        Self {
            sample_rate: format.sample_rate,
            outputs: vec![side(format.output_channels)],
            inputs: if format.input_channels > 0 { vec![side(format.input_channels)] } else { Vec::new() },
        }
    }
}

/// A device other than the main one, and how it keeps up with it.
#[derive(Debug, Clone)]
pub struct Link {
    pub device: DeviceRef,
    /// `Input`: it feeds the main device; `Output`: the main device feeds it.
    pub kind: DeviceKind,
    /// The rate the device runs at: its sound is converted where it is not
    /// [`MultiFormat::sample_rate`].
    pub sample_rate: u32,
    pub stats: Arc<LinkStats>,
}

/// What keeps the sound going.
enum Running {
    /// One device, or one and its input, opened as [`crate::start`] does.
    Stream(Box<RunningStream>),
    Several(Vec<cpal::Stream>),
}

/// Several devices running. Dropping it stops them all.
pub struct RunningMulti {
    /// Closed under the drivers' lock.
    running: Option<Running>,
    pub format: MultiFormat,
    /// The statistics of all the devices together.
    pub stats: Arc<StreamStats>,
    /// The devices opened for the outputs, as their system knows them, in the order of the
    /// settings: the first is the main one.
    pub outputs: Vec<DeviceRef>,
    /// The devices opened for the inputs, in the order of the settings.
    pub inputs: Vec<DeviceRef>,
    /// The bridges to the devices beside the main one, in the order of the settings (outputs
    /// first). A device read as the main device's own has none.
    pub links: Vec<Link>,
}

impl RunningMulti {
    /// The devices opened, each once, the outputs first.
    pub fn devices(&self) -> Vec<DeviceRef> {
        let mut devices = self.outputs.clone();
        for device in &self.inputs {
            if !devices.contains(device) {
                devices.push(device.clone());
            }
        }
        devices
    }

    fn of(stream: RunningStream, settings: &StreamSettings) -> Self {
        let outputs = vec![stream.output_device.clone()];
        let inputs =
            stream.input_device.clone().or_else(|| settings.input_device.clone()).into_iter().collect();
        Self {
            format: MultiFormat::of(stream.format),
            stats: stream.stats.clone(),
            outputs,
            inputs,
            links: Vec::new(),
            running: Some(Running::Stream(Box::new(stream))),
        }
    }
}

impl Drop for RunningMulti {
    fn drop(&mut self) {
        match self.running.take() {
            // takes the lock itself
            Some(Running::Stream(stream)) => drop(stream),
            Some(Running::Several(streams)) => {
                let _drivers = drivers();
                drop(streams);
                if self.stats.hints_refused.load(Ordering::Relaxed) {
                    warn!("the system gave the audio thread no performance hints");
                }
            }
            None => {}
        }
    }
}

/// Opens the devices of `settings`, builds the callback for their format and starts calling it
/// with the input and output of all the devices at once ([`MultiFormat`]): whole periods of the
/// channels of the devices one after the other, in the order of the settings.
///
/// One output alone, or one output and an input of its own card that can share a rate (for ASIO, JACK
/// and USB, of its driver device), open as [`crate::start`] opens them: no bridge, the input's period
/// is not asked for. The system tells the card and the rates; where it cannot tell the card, or for
/// an input left to the default device, the input is another card's.
///
/// Otherwise the first output is the main device: its clock calls the callback. The other devices
/// run on clocks of their own, joined to it by bridges that follow the difference of the clocks
/// ([`Link`]), also those of another card of the same backend. Each bridge gets going in about two
/// tenths of a second, and adds a cushion to the delay ([`LinkStats::fill_frames`] tells): a period
/// of each side and what their calls are late by, 9 to 27 ms with the usual periods, 10 more with a
/// device whose calls come late at times; and for the first minute, while that is learned, a period
/// more. The first input of the main device's own card (ASIO, JACK: its own driver) is read as it
/// is, as `start` reads it: it has the main device's clock, and no delay.
///
/// The callback is called at the rate the main device is set to: no other device moves it, but the
/// input of its own card, which the output follows where it can, so that a turntable is read with no
/// delay; an input too slow for music, as a headset's microphone is, it does not follow, and that is
/// read through a bridge. Each of the others runs at the callback's rate if it takes it, else at its
/// own ([`Link::sample_rate`]), and its bridge converts.
///
/// A device opens once ([`AudioError::DeviceTwice`]), and ASIO loads one driver at a time
/// ([`AudioError::OneAsioDriver`]). The USB cards and the devices held alone ([`Backend::Usb`],
/// [`Backend::WasapiExclusive`]) drive their device on their own: they only run by themselves, with
/// the inputs of their card ([`AudioError::NotWithOtherDevices`]). [`check_settings`] tells all that
/// before anything is opened.
pub fn start_multi<C: AudioCallback>(
    settings: &MultiSettings,
    mut make_callback: impl FnMut(&MultiFormat) -> C,
) -> Result<RunningMulti, AudioError> {
    match plan::route(settings, same_card, open::one_rate)? {
        Route::Stream(single) => {
            let stream = crate::start(&single, |format| make_callback(&MultiFormat::of(format)))?;
            Ok(RunningMulti::of(stream, &single))
        }
        #[cfg(windows)]
        Route::Held(card) => open::start_held(&card, make_callback),
        #[cfg(not(windows))]
        Route::Held(card) => Err(AudioError::BackendUnavailable(card.backend)),
        Route::Several => open::start(settings, make_callback),
    }
}

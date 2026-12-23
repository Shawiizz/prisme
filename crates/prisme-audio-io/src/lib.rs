//! Sound card input and output.
//!
//! The rest of Prisme only sees [`AudioCallback`]: one call per audio period with the
//! interleaved input (turntables) and output buffers. This crate opens the devices of
//! the chosen [`Backend`] (WASAPI, or ASIO for the lowest latency) and calls it. [`start`]
//! opens one device, and its input; [`start_multi`] several, whose channels the callback sees
//! one after the other. What can be opened together is told before anything is opened:
//! [`check_settings`] for the devices of a request (a device opens once, ASIO loads one driver at
//! a time, USB cards and devices held alone run by themselves), [`can_open_together`] for two
//! backends.

mod bridge;
mod devices;
mod formats;
pub mod latency;
mod multi;
mod perf;
mod stream;
mod usb;
#[cfg(windows)]
mod wasapi_exclusive;
#[cfg(windows)]
mod windows_cards;

pub use bridge::LinkStats;
pub use devices::{
    base_device_name, default_output, is_available, list_devices, system_devices, Backend, Card, DeviceInfo,
    DeviceKind, DeviceRef, Present,
};
pub use multi::{
    can_open_together, check_settings, start_multi, Endpoint, Link, MultiFormat, MultiSettings, RunningMulti,
    Side,
};
pub use stream::{output_opens, start, RunningStream, StreamFormat, StreamSettings, StreamStats};
pub use usb::{asks as usb_asks, set_usb_host, OpenedCard, UsbCard, UsbHost};

/// Called on the audio thread once per period. Must be real-time safe.
pub trait AudioCallback: Send + 'static {
    /// `input`: interleaved samples from the input device (`input_channels` per frame),
    /// possibly shorter than the output if the input is late (pad with silence).
    /// `output`: interleaved buffer to fill (`output_channels` per frame).
    fn process(&mut self, input: &[f32], input_channels: usize, output: &mut [f32], output_channels: usize);
}

#[derive(Debug, thiserror::Error)]
pub enum AudioError {
    #[error("no audio output device found")]
    NoOutputDevice,
    #[error("audio device not found: {0}")]
    DeviceNotFound(String),
    #[error("{0} is not available on this computer")]
    BackendUnavailable(Backend),
    #[error("unsupported sample format {0:?}")]
    UnsupportedFormat(cpal::SampleFormat),
    #[error("the input runs at {input} Hz but the output at {output} Hz; set both devices to the same rate")]
    SampleRateMismatch { input: u32, output: u32 },
    /// Several devices: an output beside the main one does not take the main one's rate.
    #[error(
        "the output {device} runs at {rate} Hz but the main one at {main} Hz; set both to the same rate"
    )]
    OutputRateMismatch { device: String, rate: u32, main: u32 },
    /// Several devices: one is listed twice, and a device opens once.
    #[error("{0} is listed twice: a device opens once")]
    DeviceTwice(String),
    /// Several devices: two ASIO drivers, of which one is loaded at a time.
    #[error("ASIO loads one driver at a time: {first} and {second} cannot play together")]
    OneAsioDriver { first: String, second: String },
    /// Several devices: the backend drives its device on its own, and not beside others yet.
    #[error("{0} drives its device on its own: it cannot run beside other devices yet")]
    NotWithOtherDevices(Backend),
    #[error("USB card: {0}")]
    Usb(String),
    /// The user is asked to let Prisme open the card: [`usb_asks`].
    #[error("USB card: {0} waits to be allowed")]
    UsbAsked(String),
    #[error("USB card: {0} was not allowed")]
    UsbRefused(String),
    /// Another application holds the device for itself alone.
    #[error("{0} is held by another application")]
    DeviceHeld(String),
    /// Windows does not let applications hold the device alone (its properties, Advanced).
    #[error("Windows does not let applications hold {0} alone")]
    ExclusiveRefused(String),
    #[error("Windows audio: {0}")]
    Wasapi(String),
    #[error(transparent)]
    Backend(#[from] cpal::Error),
}

impl AudioError {
    /// Whether another application holds the device (one opening it for itself alone).
    pub fn device_busy(&self) -> bool {
        match self {
            AudioError::Backend(e) => e.kind() == cpal::ErrorKind::DeviceBusy,
            AudioError::DeviceHeld(_) => true,
            _ => false,
        }
    }
}

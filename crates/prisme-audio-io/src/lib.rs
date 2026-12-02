//! Sound card input and output.
//!
//! The rest of Prisme only sees [`AudioCallback`]: one call per audio period with the
//! interleaved input (turntables) and output buffers. This crate opens the devices of
//! the chosen [`Backend`] (WASAPI, or ASIO for the lowest latency) and calls it.

mod devices;
mod formats;
pub mod latency;
mod perf;
mod stream;
mod usb;
#[cfg(windows)]
mod wasapi_exclusive;
#[cfg(windows)]
mod windows_cards;

pub use devices::{
    base_device_name, default_output, is_available, list_devices, system_devices, Backend, Card, DeviceInfo,
    DeviceKind, DeviceRef, Present,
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

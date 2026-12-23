//! The audio: its settings, the devices, the audio running and how well it keeps up.

use crate::rig::audio::settings_of;
use crate::state::{lock, AppState};
use prisme_audio_io::{usb_asks, Backend, DeviceRef, StreamStats};
use serde::Serialize;
use std::sync::atomic::Ordering;

/// A period of the audio: so many frames, so long at the device's rate.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS), ts(rename = "BufferSize"))]
pub struct BufferSizeDto {
    pub frames: u32,
    pub ms: f64,
}

impl BufferSizeDto {
    /// The periods the settings offer (frames).
    const OFFERED: [u32; 7] = [32, 64, 128, 256, 512, 1024, 2048];

    /// Those of [`Self::OFFERED`] within `range` (all if the driver does not say), at `rate`
    /// (48 kHz if it does not say), after the shortest of the range when it falls between two of
    /// them: a card held alone takes 3 ms at the shortest, 144 frames at 48 kHz.
    pub fn offered(range: Option<(u32, u32)>, rate: u32) -> Vec<Self> {
        let rate = if rate == 0 { 48_000 } else { rate };
        let offered = Self::OFFERED[0]..=Self::OFFERED[Self::OFFERED.len() - 1];
        let shortest = range
            .filter(|(min, max)| min < max && offered.contains(min) && !Self::OFFERED.contains(min))
            .map(|(min, _)| min);
        shortest
            .into_iter()
            .chain(
                Self::OFFERED.into_iter().filter(|n| range.is_none_or(|(min, max)| (min..=max).contains(n))),
            )
            .map(|frames| Self { frames, ms: f64::from(frames) * 1000.0 / f64::from(rate) })
            .collect()
    }
}

/// A device chosen in the settings: the id its system gives it, by which it is found again, and
/// its name, shown, and by which the same model is found when its id is not there (see
/// [`DeviceRef`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceChoice {
    pub id: String,
    pub name: String,
}

#[cfg(test)]
impl From<&str> for DeviceChoice {
    fn from(name: &str) -> Self {
        Self { id: name.to_owned(), name: name.to_owned() }
    }
}

impl From<&DeviceChoice> for DeviceRef {
    fn from(choice: &DeviceChoice) -> Self {
        Self { id: choice.id.clone(), name: choice.name.clone() }
    }
}

/// A device the audio opens, to play on or to come in by.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Opened {
    pub backend: Backend,
    /// The device; none for what the system plays on by default.
    pub device: Option<DeviceChoice>,
    pub buffer_frames: Option<u32>,
}

impl Opened {
    fn id(&self) -> (Backend, Option<&str>) {
        (self.backend, self.device.as_ref().map(|d| d.id.as_str()))
    }
}

/// What the audio opens: the devices of the rig, as the engine takes them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AudioSettings {
    /// The devices to play on, the first being the one that calls the engine; none: what the
    /// system plays on by default.
    pub outputs: Vec<Opened>,
    pub inputs: Vec<Opened>,
    /// Deck A is fed by a simulated turntable instead of the inputs.
    pub simulate: bool,
}

impl AudioSettings {
    /// These settings on the computer's default devices: what plays while the chosen ones are
    /// missing (an interface unplugged).
    pub fn on_default_devices(&self) -> Self {
        Self { simulate: self.simulate, ..Self::default() }
    }

    /// Whether `other` chose the same devices.
    pub fn same_devices(&self, other: &Self) -> bool {
        fn ids(opened: &[Opened]) -> Vec<(Backend, Option<&str>)> {
            opened.iter().map(Opened::id).collect()
        }
        ids(&self.outputs) == ids(&other.outputs) && ids(&self.inputs) == ids(&other.inputs)
    }

    /// The device that calls the engine, if one is chosen.
    pub fn main_output(&self) -> Option<&Opened> {
        self.outputs.first()
    }

    /// The driver of the main device: the first one to play on, else to come in by.
    pub fn backend(&self) -> Backend {
        self.outputs.first().or(self.inputs.first()).map(|o| o.backend).unwrap_or_default()
    }

    /// The audio plays on what the system plays on by default, nothing chosen.
    pub fn plays_on_the_default(&self) -> bool {
        self.outputs.iter().all(|o| o.device.is_none() && o.backend == Backend::default())
    }
}

/// A round trip measured from an output to an input.
#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS), ts(rename = "Latency"))]
pub struct LatencyDto {
    pub round_trip_ms: f64,
    pub sample_rate: u32,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct AudioInfo {
    pub backend: Backend,
    pub device: String,
    pub sample_rate: u32,
    pub output_channels: usize,
    pub input_channels: usize,
    /// Decks of the engine.
    pub decks: usize,
    pub simulated: bool,
    /// The sound card chosen in the settings while it is missing and the audio plays on the
    /// default devices meanwhile (empty: the first one a driver finds).
    pub missing: Option<String>,
}

/// The audio running, as the settings show it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS), ts(rename = "AudioInfo"))]
pub struct AudioInfoDto {
    #[serde(flatten)]
    pub info: AudioInfo,
    /// Turntables can drive the decks: the audio reads their timecode from its inputs, or
    /// simulates it.
    pub turntables: bool,
}

impl From<AudioInfo> for AudioInfoDto {
    fn from(info: AudioInfo) -> Self {
        Self { turntables: info.simulated || info.input_channels >= 2, info }
    }
}

/// The audio as the interface shows it.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(rename = "AudioState"))]
pub struct AudioStateDto {
    /// The audio running, if it does.
    pub info: Option<AudioInfoDto>,
    /// The USB card the DJ is asked to let Prisme open, or refused it.
    pub asked: Option<CardAskedDto>,
    /// The default output another application held as the audio started.
    pub busy: Option<String>,
}

/// A USB card the DJ is asked to let Prisme open (Android asks), or refused it.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(rename = "CardAsked"))]
pub struct CardAskedDto {
    pub card: String,
    pub refused: bool,
}

impl AudioStateDto {
    pub fn of(state: &AppState) -> Self {
        let plan = state.rig_plan();
        let wanted = settings_of(&plan);
        let busy = lock(&state.busy_output).clone();
        let info = lock(&state.session).as_ref().map(|s| {
            // a device held by another application is there, not missing
            let unopened = || busy.is_none() && !s.settings.same_devices(&wanted);
            let missing = plan.missing.clone().or_else(|| {
                unopened().then(|| plan.outputs.first().map(|o| o.name.clone()).unwrap_or_default())
            });
            AudioInfo { missing, ..s.info.clone() }.into()
        });
        let asked = usb_asks::asked().map(|a| CardAskedDto { card: a.card, refused: a.refused });
        Self { info, asked, busy }
    }
}

/// The channels a latency measurement may join, counted from 1.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS), ts(rename = "LatencyChannels"))]
pub struct LatencyChannelsDto {
    pub outputs: usize,
    pub inputs: usize,
}

/// How well the audio keeps up.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS), ts(rename = "AudioHealth"))]
pub struct AudioHealthDto {
    /// Periods processed too late: each one is an audible click.
    pub over_budget: u64,
    pub worst_callback_us: f64,
    pub input_underruns: u64,
    /// Input frames dropped: more had come than the output took.
    pub input_dropped: u64,
    pub device_lost: bool,
    /// The engine failed and could not be restarted: the audio is silent.
    pub engine_failed: bool,
    /// Frames per period, as the driver calls the engine (0 before the first period).
    pub period_frames: u64,
    /// How long a period lasts, once the driver has called the engine.
    pub period_ms: Option<f64>,
}

impl AudioHealthDto {
    /// The health of a stream at `sample_rate`.
    pub fn of(stats: &StreamStats, sample_rate: u32) -> Self {
        let health = Self::from(stats);
        let period_ms = (health.period_frames > 0 && sample_rate > 0)
            .then(|| health.period_frames as f64 / f64::from(sample_rate) * 1000.0);
        Self { period_ms, ..health }
    }
}

impl From<&StreamStats> for AudioHealthDto {
    fn from(s: &StreamStats) -> Self {
        Self {
            over_budget: s.over_budget.load(Ordering::Relaxed),
            worst_callback_us: s.max_callback_ns.load(Ordering::Relaxed) as f64 / 1000.0,
            input_underruns: s.input_underruns.load(Ordering::Relaxed),
            input_dropped: s.input_dropped.load(Ordering::Relaxed),
            device_lost: s.device_lost.load(Ordering::Relaxed),
            engine_failed: s.callback_failed.load(Ordering::Relaxed),
            period_frames: s.frames.load(Ordering::Relaxed) / s.callbacks.load(Ordering::Relaxed).max(1),
            period_ms: None,
        }
    }
}

//! Owns the running audio: the sound card stream lives on its own thread (it cannot move
//! between threads), the engine runs inside its callback, and the controller is handed
//! back to the application.

use crate::dto::{AudioInfo, AudioSettings};
use crate::error::{AppError, AppResult};
use crate::input_access;
use prisme_audio_io::{is_available, AudioCallback, DeviceKind, DeviceRef, StreamSettings, StreamStats};
use prisme_engine::{Engine, EngineConfig, EngineController, MAX_DECKS};
use prisme_rig::{Plan, Resolved};
use prisme_timecode::testing::{Pattern, SimulatedTurntable};
use prisme_timecode::TimecodeFormat;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Arc};
use std::thread::JoinHandle;

/// How many decks there are, and the input each reads (its first channel): what tells the decks
/// layered on one turntable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Layout {
    pub decks: usize,
    pub inputs: [Option<usize>; MAX_DECKS],
}

/// The deck layered with `deck`, if another reads the same turntable: C over A and D over B, as
/// the layers of a controller with two jogs.
pub fn layer_partner(deck: usize, layout: &Layout) -> Option<usize> {
    let input = layout.inputs[deck]?;
    (0..layout.decks.min(MAX_DECKS)).find(|&other| other != deck && layout.inputs[other] == Some(input))
}

/// Connects the engine to the sound card; optionally replaces deck 1's turntable input
/// with a simulated one, playing deck 1's record.
struct EngineCallback {
    engine: Engine,
    turntable: Option<SimulatedTurntable>,
}

impl AudioCallback for EngineCallback {
    fn process(&mut self, input: &[f32], input_channels: usize, output: &mut [f32], output_channels: usize) {
        match self.turntable.as_mut() {
            Some(t) => {
                let frames = output.len() / output_channels.max(1);
                let signal = t.render(frames);
                self.engine.process(signal, 2, output, output_channels);
            }
            None => self.engine.process(input, input_channels, output, output_channels),
        }
    }
}

/// A running audio session. Dropping it stops the audio.
pub struct AudioSession {
    /// Tells it from the sessions before and after it.
    pub id: u64,
    pub controller: EngineController,
    pub stats: Arc<StreamStats>,
    /// What the engine was built with (to build matching decoders).
    pub engine_config: EngineConfig,
    pub info: AudioInfo,
    /// What it was started with, to start it again.
    pub settings: AudioSettings,
    /// The devices and the cables it plays by: the cables change while it runs, the devices
    /// do not.
    pub plan: Plan,
    pub resolved: Resolved,
    /// The output it opened, as its system knows it.
    pub output: DeviceRef,
    /// The commands sent to restore the decks (`AppState::restore`): until the engine's status
    /// follows them, it does not show where the decks are.
    pub restored: u64,
    stop: Option<mpsc::Sender<()>>,
    thread: Option<JoinHandle<()>>,
}

impl AudioSession {
    /// How its decks are laid out on its turntables.
    pub fn layout(&self) -> Layout {
        Layout { decks: self.info.decks, inputs: self.resolved.deck_inputs }
    }

    /// The device went away (unplugged): the session must be restarted.
    pub fn device_lost(&self) -> bool {
        self.stats.device_lost.load(Ordering::Relaxed)
    }

    /// The engine failed: the audio is silent until it is restarted.
    pub fn engine_failed(&self) -> bool {
        self.stats.callback_failed.load(Ordering::Relaxed)
    }

    /// Periods processed so far.
    pub fn periods(&self) -> u64 {
        self.stats.callbacks.load(Ordering::Relaxed)
    }

    /// A session of an engine no sound card calls, for a test to read what it is sent.
    #[cfg(test)]
    pub fn idle(controller: EngineController, engine_config: EngineConfig, info: AudioInfo) -> Self {
        Self {
            id: 0,
            controller,
            stats: Arc::default(),
            engine_config,
            info,
            settings: AudioSettings::default(),
            plan: Plan::default(),
            resolved: Plan::default().resolve_whole(),
            output: DeviceRef { id: "test".into(), name: "Test".into() },
            restored: 0,
            stop: None,
            thread: None,
        }
    }
}

impl Drop for AudioSession {
    fn drop(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Whether the devices `settings` asks for are there.
pub fn devices_available(settings: &AudioSettings) -> bool {
    let backend = settings.backend;
    let output = settings.output.as_ref().map(DeviceRef::from);
    let input = settings.input.as_ref().filter(|_| !settings.simulate).map(DeviceRef::from);
    is_available(backend, DeviceKind::Output, output.as_ref())
        && input.is_none_or(|input| is_available(backend, DeviceKind::Input, Some(&input)))
}

/// The devices `settings` open.
pub fn stream_settings(settings: &AudioSettings) -> StreamSettings {
    StreamSettings {
        backend: settings.backend,
        output_device: settings.output.as_ref().map(DeviceRef::from),
        input_device: settings.input.as_ref().filter(|_| !settings.simulate).map(DeviceRef::from),
        buffer_frames: settings.buffer_frames,
    }
}

/// Starts the audio with `settings`, for `decks` decks, each turntable with its record, the
/// engine wired as `plan` says.
pub fn start(
    settings: &AudioSettings,
    plan: &Plan,
    decks: usize,
    timecodes: [&'static TimecodeFormat; MAX_DECKS],
) -> AppResult<AudioSession> {
    let stream_settings = stream_settings(settings);
    if stream_settings.input_device.is_some() && !input_access::allowed() {
        return Err(AppError::InputsNotAllowed);
    }
    let simulate = settings.simulate;
    let backend = settings.backend;
    let resolved = plan.resolve_whole();
    let deck_inputs = resolved.deck_inputs;

    type Ready = (EngineController, EngineConfig, AudioInfo, Arc<StreamStats>, DeviceRef);
    let (ready_tx, ready_rx) = mpsc::channel::<AppResult<Ready>>();
    let (stop_tx, stop_rx) = mpsc::channel::<()>();
    let thread = std::thread::Builder::new().name("prisme-audio".into()).spawn(move || {
        let mut created = None;
        let started = prisme_audio_io::start(&stream_settings, |f| {
            let mut config =
                EngineConfig { timecodes, ..EngineConfig::new(f.sample_rate, decks, timecodes[0]) };
            config.deck_inputs = deck_inputs;
            let (engine, controller) = prisme_engine::create(config);
            created = Some((controller, config));
            let turntable =
                simulate.then(|| SimulatedTurntable::new(timecodes[0], f.sample_rate, Pattern::Scratch));
            EngineCallback { engine, turntable }
        });
        match (started, created) {
            (Ok(stream), Some((controller, config))) => {
                let info = AudioInfo {
                    backend,
                    device: stream.output_device.name.clone(),
                    sample_rate: stream.format.sample_rate,
                    output_channels: stream.format.output_channels,
                    input_channels: stream.format.input_channels,
                    decks: config.decks,
                    simulated: simulate,
                    missing: None,
                };
                let ready = (controller, config, info, stream.stats.clone(), stream.output_device.clone());
                if ready_tx.send(Ok(ready)).is_ok() {
                    let _ = stop_rx.recv(); // keep the stream alive until asked to stop
                }
                drop(stream);
            }
            (Err(e), _) => {
                let _ = ready_tx.send(Err(e.into()));
            }
            (Ok(_), None) => unreachable!("the callback is built before the stream starts"),
        }
    })?;
    let (controller, engine_config, info, stats, output) =
        ready_rx.recv().map_err(|_| AppError::Other("the audio thread stopped".into()))??;
    static NEXT_ID: AtomicU64 = AtomicU64::new(1);
    Ok(AudioSession {
        id: NEXT_ID.fetch_add(1, Ordering::Relaxed),
        controller,
        stats,
        engine_config,
        info,
        settings: settings.clone(),
        plan: plan.clone(),
        resolved,
        output,
        restored: 0,
        stop: Some(stop_tx),
        thread: Some(thread),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decks_on_the_same_turntable_are_layered() {
        let layout = |decks, inputs| Layout { decks, inputs };
        let layered = layout(4, [Some(0), Some(2), Some(0), Some(2)]);
        assert_eq!([0, 1, 2, 3].map(|d| layer_partner(d, &layered)), [Some(2), Some(3), Some(0), Some(1)]);
        assert_eq!(layer_partner(0, &Layout { decks: 2, ..layered }), None, "deck C is not in use");
        let own = layout(4, [Some(0), Some(2), Some(4), Some(6)]);
        assert_eq!([0, 1, 2, 3].map(|d| layer_partner(d, &own)), [None; 4]);
        assert_eq!(layer_partner(0, &layout(2, [None; MAX_DECKS])), None, "no turntable");
    }
}

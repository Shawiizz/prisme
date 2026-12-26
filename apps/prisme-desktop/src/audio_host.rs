//! Owns the running audio: the sound card stream lives on its own thread (it cannot move
//! between threads), the engine runs inside its callback, and the controller is handed
//! back to the application.

use crate::dto::{AudioInfo, AudioSettings, Opened};
use crate::error::{AppError, AppResult};
use crate::input_access;
use prisme_audio_io::{
    is_available, plain_device_name, start_multi, AudioCallback, DeviceKind, DeviceRef, Endpoint,
    MultiFormat, MultiSettings, StreamSettings, StreamStats,
};
use prisme_engine::{ChannelSet, Engine, EngineConfig, EngineController, MAX_DECKS};
use prisme_rig::{Plan, Resolved};
use prisme_timecode::testing::{Pattern, SimulatedTurntable};
use prisme_timecode::TimecodeFormat;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Arc};
use std::thread::JoinHandle;

/// How many decks there are, and the inputs each reads: what tells the decks
/// layered on one turntable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Layout {
    pub decks: usize,
    pub inputs: [ChannelSet; MAX_DECKS],
}

/// The deck layered with `deck`, if another reads the same turntable: C over A and D over B, as
/// the layers of a controller with two jogs.
pub fn layer_partner(deck: usize, layout: &Layout) -> Option<usize> {
    let input = layout.inputs[deck];
    let same = |&other: &usize| other != deck && layout.inputs[other] == input;
    (0..layout.decks.min(MAX_DECKS)).find(same).filter(|_| !input.is_empty())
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
    /// What the devices of the plan were opened as.
    pub format: MultiFormat,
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

    /// Nothing is heard of it, whatever is played: its device went away or no longer runs, or its
    /// engine failed.
    pub fn is_down(&self) -> bool {
        self.device_lost() || self.engine_failed() || self.stats.stalled.load(Ordering::Relaxed)
    }

    /// The engine failed: the audio is silent until it is restarted.
    pub fn engine_failed(&self) -> bool {
        self.stats.callback_failed.load(Ordering::Relaxed)
    }

    /// Periods processed so far.
    pub fn periods(&self) -> u64 {
        self.stats.callbacks.load(Ordering::Relaxed)
    }

    /// A session of an engine no sound card calls, for a test to read what it is sent: on a card
    /// with four channels each way.
    #[cfg(test)]
    pub fn idle(controller: EngineController, engine_config: EngineConfig, info: AudioInfo) -> Self {
        let four = || vec![prisme_audio_io::Side { offset: 0, channels: 4 }];
        Self {
            id: 0,
            controller,
            stats: Arc::default(),
            engine_config,
            format: MultiFormat { sample_rate: info.sample_rate, outputs: four(), inputs: four() },
            info,
            settings: AudioSettings::default(),
            plan: Plan::default(),
            resolved: Plan::default().resolve(&[], &[]),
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
    let there = |kind, opened: &Opened| {
        is_available(opened.backend, kind, opened.device.as_ref().map(DeviceRef::from).as_ref())
    };
    settings.outputs.iter().all(|o| there(DeviceKind::Output, o))
        && (settings.simulate || settings.inputs.iter().all(|i| there(DeviceKind::Input, i)))
}

/// The devices `settings` opens, as the audio takes them: the default output when none is chosen,
/// and no input with the simulated turntable, which is the only one.
pub fn multi_settings(settings: &AudioSettings) -> MultiSettings {
    let endpoint = |opened: &Opened| Endpoint {
        backend: opened.backend,
        device: opened.device.as_ref().map(DeviceRef::from),
        buffer_frames: opened.buffer_frames,
    };
    let mut outputs: Vec<Endpoint> = settings.outputs.iter().map(endpoint).collect();
    if outputs.is_empty() {
        outputs.push(Endpoint::default());
    }
    let inputs = if settings.simulate {
        Vec::new()
    } else {
        settings.inputs.iter().filter(|i| i.device.is_some()).map(endpoint).collect()
    };
    MultiSettings { outputs, inputs }
}

/// The main device of `settings` alone, and the first device it comes in by: what tells whether
/// it is free.
pub fn main_stream(settings: &AudioSettings) -> StreamSettings {
    let device = |opened: Option<&Opened>| opened.and_then(|o| o.device.as_ref()).map(DeviceRef::from);
    StreamSettings {
        backend: settings.backend(),
        output_device: device(settings.outputs.first()),
        input_device: device(settings.inputs.first()).filter(|_| !settings.simulate),
        buffer_frames: settings.outputs.first().or(settings.inputs.first()).and_then(|o| o.buffer_frames),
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
    let devices = multi_settings(settings);
    if !devices.inputs.is_empty() && !input_access::allowed() {
        return Err(AppError::InputsNotAllowed);
    }
    let simulate = settings.simulate;
    let backend = settings.backend();
    let wired = plan.clone();

    type Ready =
        (EngineController, EngineConfig, AudioInfo, Arc<StreamStats>, DeviceRef, Resolved, MultiFormat);
    let (ready_tx, ready_rx) = mpsc::channel::<AppResult<Ready>>();
    let (stop_tx, stop_rx) = mpsc::channel::<()>();
    let thread = std::thread::Builder::new().name("prisme-audio".into()).spawn(move || {
        let mut created = None;
        let started = start_multi(&devices, |f| {
            let resolved = wired.resolve(&f.outputs, &f.inputs);
            let mut config =
                EngineConfig { timecodes, ..EngineConfig::new(f.sample_rate, decks, timecodes[0]) };
            config.deck_inputs = resolved.deck_inputs;
            let (engine, controller) = prisme_engine::create(config);
            created = Some((controller, config, resolved));
            let turntable =
                simulate.then(|| SimulatedTurntable::new(timecodes[0], f.sample_rate, Pattern::Scratch));
            EngineCallback { engine, turntable }
        });
        match (started, created) {
            (Ok(running), Some((controller, config, resolved))) => {
                let main = running.outputs[0].clone();
                let mut opened = wired.outputs.iter();
                let planned = opened.find(|e| e.handle.as_ref().is_some_and(|h| h.id == main.id));
                let info = AudioInfo {
                    backend,
                    device: planned.map_or_else(|| plain_device_name(&main.name), |e| e.name.clone()),
                    sample_rate: running.format.sample_rate,
                    decks: config.decks,
                    simulated: simulate,
                    missing: None,
                };
                let format = running.format.clone();
                let ready = (controller, config, info, running.stats.clone(), main, resolved, format);
                if ready_tx.send(Ok(ready)).is_ok() {
                    let _ = stop_rx.recv(); // keep the devices open until asked to stop
                }
                drop(running);
            }
            (Err(e), _) => {
                let _ = ready_tx.send(Err(e.into()));
            }
            (Ok(_), None) => unreachable!("the callback is built before the devices start"),
        }
    })?;
    let (controller, engine_config, info, stats, output, resolved, format) =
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
        format,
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
        let layout = |decks, inputs: [Option<usize>; MAX_DECKS]| Layout {
            decks,
            inputs: inputs.map(ChannelSet::pairs),
        };
        let layered = layout(4, [Some(0), Some(2), Some(0), Some(2)]);
        assert_eq!([0, 1, 2, 3].map(|d| layer_partner(d, &layered)), [Some(2), Some(3), Some(0), Some(1)]);
        assert_eq!(layer_partner(0, &Layout { decks: 2, ..layered }), None, "deck C is not in use");
        let own = layout(4, [Some(0), Some(2), Some(4), Some(6)]);
        assert_eq!([0, 1, 2, 3].map(|d| layer_partner(d, &own)), [None; 4]);
        assert_eq!(layer_partner(0, &layout(2, [None; MAX_DECKS])), None, "no turntable");
    }
}

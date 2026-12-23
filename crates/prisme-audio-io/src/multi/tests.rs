//! The aggregate as the stream calls it, the devices beside the main one played by bridges and
//! rings: no device is opened.

use super::aggregate::{gather, scatter, Aggregate, Input, Output, Parts};
use super::*;
use crate::bridge::sim::{distortion_db, Beat, RATE};
use crate::bridge::{bridge, Clock, Spec};
use crate::stream::{Renderer, StreamFormat};
use std::f64::consts::TAU;
use std::sync::atomic::AtomicU64;
use std::sync::Mutex;

const FRAMES: usize = 480;
/// A period of the rig, in nanoseconds.
const PERIOD: u64 = 10_000_000;

/// What a callback was called with, and what it plays: channel `n` carries `0.05 (n + 1)`.
#[derive(Default)]
struct Calls {
    input: Vec<f32>,
    input_channels: usize,
    output_channels: usize,
    output_frames: usize,
    count: usize,
}

struct Probe(Arc<Mutex<Calls>>);

impl AudioCallback for Probe {
    fn process(&mut self, input: &[f32], input_channels: usize, output: &mut [f32], output_channels: usize) {
        let mut calls = self.0.lock().unwrap();
        calls.input = input.to_vec();
        calls.input_channels = input_channels;
        calls.output_channels = output_channels;
        calls.output_frames = output.len() / output_channels;
        calls.count += 1;
        for frame in output.chunks_exact_mut(output_channels) {
            for (channel, sample) in frame.iter_mut().enumerate() {
                *sample = 0.05 * (channel + 1) as f32;
            }
        }
    }
}

/// A main device of two channels with its own input of two (a ring), another input of two and
/// another output of two (bridges), the callback in between.
struct Rig {
    clock: Clock,
    time: &'static AtomicU64,
    stats: Arc<StreamStats>,
    calls: Arc<Mutex<Calls>>,
    renderer: Renderer<Aggregate<Probe>>,
    native: rtrb::Producer<f32>,
    input_device: crate::bridge::Writer,
    output_device: crate::bridge::Reader,
    input_link: Arc<LinkStats>,
    output_link: Arc<LinkStats>,
}

impl Rig {
    fn new(with_native_input: bool) -> Self {
        let (clock, time) = Clock::manual();
        let stats = Arc::new(StreamStats::default());
        let (input_device, reader, input_link) =
            bridge(Spec { channels: 2, written: RATE, read: RATE, kind: DeviceKind::Input }, stats.clone());
        let (writer, output_device, output_link) =
            bridge(Spec { channels: 2, written: RATE, read: RATE, kind: DeviceKind::Output }, stats.clone());
        let (native, ring) = rtrb::RingBuffer::<f32>::new(RATE as usize);
        let sides = plan::sides(&[2, 2]);
        let mut inputs = Vec::new();
        let mut side = 0;
        if with_native_input {
            inputs.push(Input { reader: None, side: sides[side] });
            side += 1;
        }
        inputs.push(Input { reader: Some(reader), side: sides[side] });
        let calls = Arc::new(Mutex::new(Calls::default()));
        let parts = Parts {
            clock,
            stats: stats.clone(),
            inputs,
            outputs: vec![Output { writer, side: Side { offset: 2, channels: 2 } }],
            main_channels: 2,
            links: vec![input_link.clone(), output_link.clone()],
        };
        let aggregate = Aggregate::new(Probe(calls.clone()), parts);
        let format = StreamFormat {
            sample_rate: RATE,
            input_channels: if with_native_input { 2 } else { 0 },
            output_channels: 2,
            buffer_frames: None,
        };
        let renderer = Renderer::new(aggregate, with_native_input.then_some(ring), format, stats.clone());
        Self {
            clock,
            time,
            stats,
            calls,
            renderer,
            native,
            input_device,
            output_device,
            input_link,
            output_link,
        }
    }

    /// One period of everything: the devices beside the main one and the main one itself. What the
    /// main device played, and what the other output got.
    fn period(&mut self, native_level: [f32; 2], input_level: [f32; 2]) -> (Vec<f32>, Vec<f32>) {
        self.time.fetch_add(PERIOD, Ordering::Relaxed);
        let frames = |level: [f32; 2]| level.iter().copied().cycle().take(2 * FRAMES).collect::<Vec<f32>>();
        if self.native.slots() >= 2 * FRAMES {
            let _ = self.native.push_entire_slice(&frames(native_level));
        }
        self.input_device.write(&frames(input_level), self.clock.now());
        let mut played = vec![0.0; 2 * FRAMES];
        self.renderer.render(&mut played);
        let mut other = vec![0.0; 2 * FRAMES];
        self.output_device.read(&mut other, self.clock.now());
        (played, other)
    }
}

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-4
}

#[test]
fn the_callback_sees_the_channels_of_the_devices_one_after_the_other() {
    let mut rig = Rig::new(true);
    let (mut played, mut other) = (Vec::new(), Vec::new());
    for _ in 0..40 {
        (played, other) = rig.period([0.1, 0.2], [0.3, 0.4]);
    }
    let calls = rig.calls.lock().unwrap();
    assert_eq!((calls.input_channels, calls.output_channels, calls.output_frames), (4, 4, FRAMES));
    let last = &calls.input[calls.input.len() - 4..];
    assert!(last.iter().zip([0.1, 0.2, 0.3, 0.4]).all(|(&got, want)| near(got, want)), "{last:?}");
    // the main device plays the first two channels of the callback, the other the next two
    let (played, other) = (&played[played.len() - 2..], &other[other.len() - 2..]);
    assert!(near(played[0], 0.05) && near(played[1], 0.10), "{played:?}");
    assert!(near(other[0], 0.15) && near(other[1], 0.20), "{other:?}");
    assert_eq!(rig.stats.callbacks.load(Ordering::Relaxed), 40);
    assert_eq!(rig.stats.frames.load(Ordering::Relaxed), 40 * FRAMES as u64);
}

#[test]
fn a_device_not_there_yet_is_silence_on_its_channels_and_the_others_play() {
    let mut rig = Rig::new(true);
    let (played, other) = rig.period([0.1, 0.2], [0.3, 0.4]);
    let calls = rig.calls.lock().unwrap();
    assert!(calls.input.chunks_exact(4).all(|frame| near(frame[0], 0.1) && near(frame[1], 0.2)));
    assert!(
        calls.input.chunks_exact(4).all(|frame| frame[2] == 0.0 && frame[3] == 0.0),
        "the bridge is filling"
    );
    assert!(played.chunks_exact(2).all(|frame| near(frame[0], 0.05) && near(frame[1], 0.10)));
    assert!(other.iter().all(|&s| s == 0.0), "and the one it feeds is quiet until its cushion is there");
}

#[test]
fn a_main_device_without_an_input_of_its_own_still_reads_the_inputs_beside_it() {
    let mut rig = Rig::new(false);
    for _ in 0..40 {
        rig.period([0.0, 0.0], [0.3, 0.4]);
    }
    let calls = rig.calls.lock().unwrap();
    assert_eq!((calls.input_channels, calls.output_channels), (2, 4));
    let last = &calls.input[calls.input.len() - 2..];
    assert!(near(last[0], 0.3) && near(last[1], 0.4), "{last:?}");
}

#[test]
fn the_statistics_tell_the_largest_drift_of_the_links() {
    let mut rig = Rig::new(true);
    rig.input_link.drift_ppm.store(40, Ordering::Relaxed);
    rig.output_link.drift_ppm.store(-120, Ordering::Relaxed);
    rig.period([0.0; 2], [0.0; 2]);
    assert_eq!(rig.stats.drift_ppm.load(Ordering::Relaxed), -120);
    rig.output_link.drift_ppm.store(70, Ordering::Relaxed);
    rig.period([0.0; 2], [0.0; 2]);
    assert_eq!(rig.stats.drift_ppm.load(Ordering::Relaxed), 70);
}

#[test]
fn no_input_at_all_is_told_as_none() {
    let stats = Arc::new(StreamStats::default());
    let calls = Arc::new(Mutex::new(Calls::default()));
    let parts = Parts {
        clock: Clock::manual().0,
        stats,
        inputs: Vec::new(),
        outputs: Vec::new(),
        main_channels: 2,
        links: Vec::new(),
    };
    let mut aggregate = Aggregate::new(Probe(calls.clone()), parts);
    let mut output = vec![9.0; 8];
    aggregate.process(&[], 0, &mut output, 2);
    let calls = calls.lock().unwrap();
    assert_eq!((calls.input.len(), calls.input_channels, calls.output_channels), (0, 0, 2));
    assert_eq!(output, [0.05, 0.10, 0.05, 0.10, 0.05, 0.10, 0.05, 0.10]);
}

#[test]
fn columns_are_gathered_from_the_frames_and_scattered_back() {
    let frames = [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0];
    let mut lane = [0.0; 4];
    gather(&frames, 4, Side { offset: 1, channels: 2 }, &mut lane);
    assert_eq!(lane, [2.0, 3.0, 6.0, 7.0]);
    let mut into = [0.0; 8];
    scatter(&lane, &mut into, 4, Side { offset: 2, channels: 2 });
    assert_eq!(into, [0.0, 0.0, 2.0, 3.0, 0.0, 0.0, 6.0, 7.0]);
    // fewer frames than the lane has room for leave the rest alone
    let mut lane = [9.0; 6];
    gather(&frames, 4, Side { offset: 0, channels: 2 }, &mut lane);
    assert_eq!(lane, [1.0, 2.0, 5.0, 6.0, 9.0, 9.0]);
}

#[test]
fn what_start_opens_is_one_output_and_its_input_for_the_callback() {
    let settings = StreamSettings {
        backend: Backend::Asio,
        output_device: Some(DeviceRef { id: "umc".into(), name: "UMC".into() }),
        input_device: Some(DeviceRef { id: "umc".into(), name: "UMC".into() }),
        buffer_frames: Some(128),
    };
    let multi = MultiSettings::from(&settings);
    assert_eq!(multi.outputs.len(), 1);
    assert_eq!(multi.inputs.len(), 1);
    assert!(multi.inputs[0].buffer_frames == Some(128) && multi.outputs[0].backend == Backend::Asio);
    let Ok(plan::Route::Stream(back)) = plan::route(&multi, crate::devices::same_card, |_| false) else {
        panic!("not as start opens them")
    };
    assert_eq!(back.output_device, settings.output_device);
    assert_eq!(back.input_device, settings.input_device);
    assert_eq!(back.buffer_frames, Some(128));
    let none = MultiSettings::from(&StreamSettings::default());
    assert!(none.inputs.is_empty());
}

#[test]
fn the_format_of_one_device_is_its_sides_from_the_first_channel() {
    let format = MultiFormat::of(StreamFormat {
        sample_rate: 44_100,
        input_channels: 4,
        output_channels: 6,
        buffer_frames: None,
    });
    assert_eq!(format.outputs, [Side { offset: 0, channels: 6 }]);
    assert_eq!(format.inputs, [Side { offset: 0, channels: 4 }]);
    assert_eq!((format.output_channels(), format.input_channels()), (6, 4));
    let none = MultiFormat::of(StreamFormat {
        sample_rate: 48_000,
        input_channels: 0,
        output_channels: 2,
        buffer_frames: None,
    });
    assert!(none.inputs.is_empty());
}

#[test]
fn nothing_to_play_on_is_no_output_device() {
    let result = start_multi(&MultiSettings::default(), |_| Probe(Arc::default()));
    assert!(matches!(result, Err(AudioError::NoOutputDevice)));
}

#[test]
fn a_device_held_alone_does_not_start_beside_another() {
    let endpoint = |backend| Endpoint { backend, device: None, buffer_frames: None };
    let settings = MultiSettings {
        outputs: vec![endpoint(Backend::SYSTEM), endpoint(Backend::Usb)],
        inputs: Vec::new(),
    };
    let result = start_multi(&settings, |_| Probe(Arc::default()));
    assert!(matches!(result, Err(AudioError::NotWithOtherDevices(Backend::Usb))));
}

/// Passes the first two channels it hears on to the two after the main device's own.
struct Wire;

impl AudioCallback for Wire {
    fn process(&mut self, input: &[f32], input_channels: usize, output: &mut [f32], output_channels: usize) {
        for (heard, played) in
            input.chunks_exact(input_channels).zip(output.chunks_exact_mut(output_channels))
        {
            played[2..4].copy_from_slice(&heard[..2]);
        }
    }
}

#[test]
fn a_tone_crosses_three_clocks_and_comes_out_as_clean_as_it_went_in() {
    crosses_three_clocks([RATE; 3]);
}

#[test]
fn a_tone_crosses_three_rates_as_well() {
    // the turntables' interface at 44.1 kHz, the main device at 48, and one more at 96
    crosses_three_clocks([44_100, 48_000, 96_000]);
}

/// A tone from an input to an output beside the main device, each of the three at its rate and on
/// its clock.
fn crosses_three_clocks([rate_in, rate_main, rate_out]: [u32; 3]) {
    let seconds = 160.0;
    let (ppm_in, ppm_main, ppm_out) = (80.0, -40.0, 120.0);
    let period = |rate: u32, frames: usize| [frames * rate as usize / RATE as usize];
    let (clock, time) = Clock::manual();
    let stats = Arc::new(StreamStats::default());
    let (mut input_device, reader, input_link) = bridge(
        Spec { channels: 2, written: rate_in, read: rate_main, kind: DeviceKind::Input },
        stats.clone(),
    );
    let (writer, mut output_device, output_link) = bridge(
        Spec { channels: 2, written: rate_main, read: rate_out, kind: DeviceKind::Output },
        stats.clone(),
    );
    let parts = Parts {
        clock,
        stats: stats.clone(),
        inputs: vec![Input { reader: Some(reader), side: Side { offset: 0, channels: 2 } }],
        outputs: vec![Output { writer, side: Side { offset: 2, channels: 2 } }],
        main_channels: 2,
        links: vec![input_link.clone(), output_link.clone()],
    };
    let format =
        StreamFormat { sample_rate: rate_main, input_channels: 0, output_channels: 2, buffer_frames: None };
    let mut main = Renderer::new(Aggregate::new(Wire, parts), None, format, stats.clone());

    let mut beats = [
        Beat::new(rate_in, &period(rate_in, 480), ppm_in, 0.000_5, None, 0.001_3, 1),
        Beat::new(rate_main, &period(rate_main, 256), ppm_main, 0.000_5, None, 0.002_9, 2),
        Beat::new(rate_out, &period(rate_out, 512), ppm_out, 0.000_5, None, 0.004_1, 3),
    ];
    let tone = 1000.0;
    let input_rate = f64::from(rate_in) * (1.0 + ppm_in * 1e-6);
    let (mut made, mut previous, mut step) = (0u64, 0.0f32, 0.0f32);
    let (mut window, mut windows) = (Vec::new(), Vec::new());
    loop {
        let next = (0..3).min_by(|&a, &b| beats[a].next.total_cmp(&beats[b].next)).unwrap_or(0);
        let (at, size) = beats[next].pop();
        if at > seconds {
            break;
        }
        let nanos = (at * 1e9) as u64;
        match next {
            0 => {
                let sent: Vec<f32> = (0..size)
                    .flat_map(|frame| {
                        let phase = TAU * tone * (made + frame as u64) as f64 / input_rate;
                        [(0.5 * phase.sin()) as f32, (0.25 * (phase + 0.3).sin()) as f32]
                    })
                    .collect();
                made += size as u64;
                input_device.write(&sent, nanos);
            }
            1 => {
                time.store(nanos, Ordering::Relaxed);
                main.render(&mut vec![0.0; 2 * size]);
            }
            _ => {
                let mut heard = vec![0.0; 2 * size];
                output_device.read(&mut heard, nanos);
                for frame in heard.chunks_exact(2) {
                    if at > 3.0 {
                        step = step.max((frame[0] - previous).abs());
                    }
                    previous = frame[0];
                    if at > 100.0 && windows.len() < 3 {
                        window.push(frame[0]);
                        if window.len() == 8192 {
                            let cycles = tone / (f64::from(rate_out) * (1.0 + ppm_out * 1e-6));
                            windows.push(distortion_db(&window, cycles));
                            window.clear();
                        }
                    }
                }
            }
        }
    }
    println!(
        "chain: step {step:.4} distortion {windows:?} in {} ppm out {} ppm worst {} ppm; in {} frames out {} frames",
        input_link.drift_ppm.load(Ordering::Relaxed),
        output_link.drift_ppm.load(Ordering::Relaxed),
        stats.drift_ppm.load(Ordering::Relaxed),
        input_link.fill_frames.load(Ordering::Relaxed),
        output_link.fill_frames.load(Ordering::Relaxed),
    );
    assert_eq!(stats.underruns.load(Ordering::Relaxed) + stats.overruns.load(Ordering::Relaxed), 0);
    assert_eq!(
        stats.input_underruns.load(Ordering::Relaxed) + stats.input_dropped.load(Ordering::Relaxed),
        0
    );
    assert!(step < (0.5 * TAU * tone / f64::from(rate_out)) as f32 * 1.02, "{step}");
    assert!(!windows.is_empty() && windows.iter().all(|&db| db < -85.0), "{windows:?}");
    // each device against the main one: 80 and -40 ppm, 120 and -40 ppm
    let (drift_in, drift_out) =
        (input_link.drift_ppm.load(Ordering::Relaxed), output_link.drift_ppm.load(Ordering::Relaxed));
    assert!((drift_in - 120).abs() < 8, "{drift_in}");
    assert!((drift_out - 160).abs() < 8, "{drift_out}");
    assert_eq!(stats.drift_ppm.load(Ordering::Relaxed), drift_out);
}

/// Plays what it hears on the main device's own two channels.
struct Mirror;

impl AudioCallback for Mirror {
    fn process(&mut self, input: &[f32], input_channels: usize, output: &mut [f32], output_channels: usize) {
        for (heard, played) in
            input.chunks_exact(input_channels).zip(output.chunks_exact_mut(output_channels))
        {
            played[..2].copy_from_slice(&heard[..2]);
        }
    }
}

#[test]
fn an_input_of_another_card_of_the_same_backend_follows_the_main_devices_clock() {
    // the card of the turntables runs 150 ppm fast on the card of the main output
    follows_the_main_device(RATE, RATE, 150.0);
}

#[test]
fn a_slow_microphone_of_another_card_follows_the_main_device_at_its_own_rate() {
    follows_the_main_device(16_000, 48_000, 150.0);
}

#[test]
fn an_input_of_the_main_card_at_another_rate_is_read_through_a_bridge() {
    // one clock for both sides: a headset's microphone, and a card that Windows set apart
    follows_the_main_device(16_000, 48_000, 0.0);
    follows_the_main_device(44_100, 48_000, 0.0);
}

/// A tone from an input to the main device, each at its rate, the input's clock `ppm` fast: joined as
/// a card's two sides are.
fn follows_the_main_device(rate_in: u32, rate_main: u32, ppm: f64) {
    let seconds = 160.0;
    let period = |rate: u32, frames: usize| [frames * rate as usize / RATE as usize];
    let (clock, time) = Clock::manual();
    let stats = Arc::new(StreamStats::default());
    let format =
        StreamFormat { sample_rate: rate_main, input_channels: 2, output_channels: 2, buffer_frames: None };
    let (mut main, mut card, link) = open::bridged(Mirror, format, rate_in, clock, &stats);

    let mut beats = [
        Beat::new(rate_in, &period(rate_in, 480), ppm, 0.000_5, None, 0.001_3, 1),
        Beat::new(rate_main, &period(rate_main, 512), 0.0, 0.000_5, None, 0.004_1, 2),
    ];
    let tone = 1000.0;
    let card_rate = f64::from(rate_in) * (1.0 + ppm * 1e-6);
    let (mut made, mut previous, mut step) = (0u64, 0.0f32, 0.0f32);
    let (mut window, mut windows) = (Vec::new(), Vec::new());
    loop {
        let next = usize::from(beats[1].next < beats[0].next);
        let (at, size) = beats[next].pop();
        if at > seconds {
            break;
        }
        let nanos = (at * 1e9) as u64;
        time.store(nanos, Ordering::Relaxed);
        if next == 0 {
            let sent: Vec<f32> = (0..size)
                .flat_map(|frame| {
                    let phase = TAU * tone * (made + frame as u64) as f64 / card_rate;
                    [(0.5 * phase.sin()) as f32, (0.25 * (phase + 0.3).sin()) as f32]
                })
                .collect();
            made += size as u64;
            card.write(&sent, nanos);
        } else {
            let mut played = vec![0.0; 2 * size];
            main.render(&mut played);
            for frame in played.chunks_exact(2) {
                if at > 3.0 {
                    step = step.max((frame[0] - previous).abs());
                }
                previous = frame[0];
                if at > 100.0 && windows.len() < 3 {
                    window.push(frame[0]);
                    if window.len() == 8192 {
                        windows.push(distortion_db(&window, tone / f64::from(rate_main)));
                        window.clear();
                    }
                }
            }
        }
    }
    println!(
        "another card: step {step:.4} distortion {windows:?} drift {} ppm, {} frames waiting",
        link.drift_ppm.load(Ordering::Relaxed),
        link.fill_frames.load(Ordering::Relaxed),
    );
    assert_eq!(stats.underruns.load(Ordering::Relaxed) + stats.overruns.load(Ordering::Relaxed), 0);
    assert_eq!(
        stats.input_underruns.load(Ordering::Relaxed) + stats.input_dropped.load(Ordering::Relaxed),
        0
    );
    assert!(step < (0.5 * TAU * tone / f64::from(rate_main)) as f32 * 1.02, "{step}");
    assert!(!windows.is_empty() && windows.iter().all(|&db| db < -85.0), "{windows:?}");
    let drift = link.drift_ppm.load(Ordering::Relaxed);
    assert!((f64::from(drift) - ppm).abs() < 8.0, "{drift}");
    assert_eq!(stats.drift_ppm.load(Ordering::Relaxed), drift);
}

#[test]
fn what_cannot_go_together_is_refused_before_any_device_is_opened() {
    let on = |backend, id: &str| Endpoint {
        backend,
        device: Some(DeviceRef { id: id.into(), name: id.into() }),
        buffer_frames: None,
    };
    let refused = |outputs: &[Endpoint], inputs: &[Endpoint]| {
        start_multi(&MultiSettings { outputs: outputs.to_vec(), inputs: inputs.to_vec() }, |_| {
            Probe(Arc::default())
        })
        .err()
    };
    assert!(matches!(
        refused(&[on(Backend::Asio, "umc")], &[on(Backend::Asio, "flx")]),
        Some(AudioError::OneAsioDriver { .. })
    ));
    assert!(matches!(
        refused(&[on(Backend::Wasapi, "a"), on(Backend::Wasapi, "a")], &[]),
        Some(AudioError::DeviceTwice(_))
    ));
    assert!(matches!(
        refused(&[on(Backend::Usb, "umc")], &[on(Backend::Usb, "flx")]),
        Some(AudioError::NotWithOtherDevices(Backend::Usb))
    ));
}

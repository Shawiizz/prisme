//! The bridge between two simulated clocks: each side called at the instants its own clock gives,
//! with the jitter of a system scheduler, a tone going in and what comes out measured.

mod habits;
mod rates;

use super::sim::{self, distortion_db, Beat, Habit, RATE};
use super::*;
use std::f64::consts::TAU;

#[derive(Clone, Copy, PartialEq)]
enum Who {
    Producer,
    Consumer,
}

/// A side of the bridge not called from `from` until `to` (s).
#[derive(Clone, Copy)]
struct Stall {
    who: Who,
    from: f64,
    to: f64,
}

#[derive(Clone)]
struct Scenario {
    /// The rate it is read at, and the one it is written at where that is another.
    rate: u32,
    written: Option<u32>,
    producer_ppm: f64,
    consumer_ppm: f64,
    producer_sizes: Vec<usize>,
    consumer_sizes: Vec<usize>,
    /// Of each call's instant (s).
    jitter: f64,
    /// Every so many calls of the producer, and of the consumer, one comes late by this long (s).
    spikes: [Option<(usize, f64)>; 2],
    /// What the producer, and the consumer, do now and then.
    habits: [Option<Habit>; 2],
    channels: usize,
    tone: f64,
    seconds: f64,
    kind: DeviceKind,
    stalls: Vec<Stall>,
}

impl Scenario {
    fn new(producer_ppm: f64, seconds: f64) -> Self {
        Self {
            rate: RATE,
            written: None,
            producer_ppm,
            consumer_ppm: 0.0,
            producer_sizes: vec![480],
            consumer_sizes: vec![480],
            jitter: 0.001,
            spikes: [None, None],
            habits: [None, None],
            channels: 2,
            tone: 1000.0,
            seconds,
            kind: DeviceKind::Input,
            stalls: Vec::new(),
        }
    }

    /// Written at a rate and read at another, by periods of 10 ms.
    fn rates(self, written: u32, read: u32) -> Self {
        let periods = |rate: u32| [rate as usize / 100];
        Self { rate: read, written: Some(written), ..self }.periods(&periods(written), &periods(read))
    }

    fn written(&self) -> u32 {
        self.written.unwrap_or(self.rate)
    }

    /// How much faster the producer's clock runs than the consumer's (ppm).
    fn apart(&self) -> f64 {
        ((1.0 + self.producer_ppm * 1e-6) / (1.0 + self.consumer_ppm * 1e-6) - 1.0) * 1e6
    }

    fn periods(self, producer: &[usize], consumer: &[usize]) -> Self {
        Self { producer_sizes: producer.to_vec(), consumer_sizes: consumer.to_vec(), ..self }
    }

    fn stalled(&self, who: Who, at: f64) -> bool {
        self.stalls.iter().any(|s| s.who == who && (s.from..s.to).contains(&at))
    }

    /// What channel `channel` carries: its own level and phase.
    fn level(channel: usize) -> f64 {
        0.5 / (1 + channel) as f64
    }
}

struct Outcome {
    stream: Arc<StreamStats>,
    link: Arc<LinkStats>,
    /// The largest step from a frame to the next, after the start, of the loudest channel.
    step: f32,
    /// Distortion and noise against the tone, in dB, of windows taken along the way.
    distortion: Vec<f64>,
    /// How far the ring's level was from the cushion after it had settled, lowest and highest: as
    /// the reader sees it, with the jitter of the instants, and averaged over a second.
    deviation: (f32, f32),
    smooth: (f32, f32),
    /// The least frames the ring held beyond what a period took, once settled.
    headroom: f32,
    /// How far the ratio strayed from the drift learned, in ppm, once settled.
    wobble: f32,
    /// What was learned of the drift (ppm), at 10, 20, 40 and 80 seconds.
    learning: Vec<i32>,
    /// How far what was learned of it ever was from none at all, and from the real one after
    /// twenty seconds (ppm).
    astray: f64,
    mistaken: f64,
    /// How far the ratio ever was from what the clocks make it, while the sound played (ppm).
    detuned: f64,
    /// Per channel, the energy of the output, and the frames it is of.
    energy: Vec<f64>,
    frames: u64,
    /// The cycles of the loudest channel once settled, and the frames they began and ended at.
    cycles: (u32, f64, f64),
    cushion: f32,
    /// When the bridge last ran dry or over (s).
    last_incident: f64,
}

const SETTLE: f64 = 2.0;
const WINDOW_FRAMES: usize = 8192;

fn simulate(s: &Scenario) -> Outcome {
    let stream = Arc::new(StreamStats::default());
    let spec = Spec { channels: s.channels, written: s.written(), read: s.rate, kind: s.kind };
    let (mut writer, mut reader, link) = bridge(spec, stream.clone());
    let mut producer =
        Beat::new(s.written(), &s.producer_sizes, s.producer_ppm, s.jitter, s.spikes[0], 0.0013, 1)
            .with(s.habits[0]);
    let mut consumer = Beat::new(s.rate, &s.consumer_sizes, s.consumer_ppm, s.jitter, s.spikes[1], 0.0041, 2)
        .with(s.habits[1]);
    let producer_rate = f64::from(s.written()) * (1.0 + s.producer_ppm * 1e-6);
    let mut made = 0u64;
    // the tone from a frame to the next, and what of its sine and cosine each channel carries
    let turn = (TAU * s.tone / producer_rate).sin_cos();
    let voices: Vec<(f64, f64)> = (0..s.channels)
        .map(|channel| {
            let (sin, cos) = (channel as f64 * 0.3).sin_cos();
            (Scenario::level(channel) * cos, Scenario::level(channel) * sin)
        })
        .collect();
    // a device asks for up to three periods at once as it starts
    let most = |sizes: &[usize]| vec![0.0f32; 3 * sizes.iter().max().copied().unwrap_or(0) * s.channels];
    let (mut sent, mut heard) = (most(&s.producer_sizes), most(&s.consumer_sizes));
    let mut previous = vec![0.0f32; s.channels];
    let mut outcome = Outcome {
        stream,
        link,
        step: 0.0,
        distortion: Vec::new(),
        deviation: (f32::MAX, f32::MIN),
        smooth: (f32::MAX, f32::MIN),
        headroom: f32::MAX,
        wobble: 0.0,
        learning: Vec::new(),
        astray: 0.0,
        mistaken: 0.0,
        detuned: 0.0,
        energy: vec![0.0; s.channels],
        frames: 0,
        cycles: (0, 0.0, 0.0),
        cushion: 0.0,
        last_incident: 0.0,
    };
    let mut incidents = 0;
    let (mut smoothed, mut snapshots) = (0.0f32, [10.0, 20.0, 40.0, 80.0].into_iter().peekable());
    // the windows of the loudest channel measured for distortion: when they start, what they hold
    let starts: Vec<f64> = if s.seconds < 26.0 {
        vec![s.seconds * 0.6]
    } else {
        (1..).map(|n| f64::from(n) * 40.0 - 15.0).take_while(|&t| t + 1.0 < s.seconds).collect()
    };
    let mut windows = starts.iter().copied();
    let mut next_window = windows.next();
    let mut window: Vec<f32> = Vec::new();
    let converged = s.seconds * 0.4;

    loop {
        let (at_producer, at_consumer) = (producer.next, consumer.next);
        let at = at_producer.min(at_consumer);
        if at > s.seconds {
            break;
        }
        let nanos = (at * 1e9) as Nanos;
        if at_producer <= at_consumer {
            let (_, size) = producer.pop();
            let (mut sin, mut cos) = (TAU * s.tone * made as f64 / producer_rate).sin_cos();
            for frame in sent[..size * s.channels].chunks_exact_mut(s.channels) {
                for (sample, &(sin_part, cos_part)) in frame.iter_mut().zip(&voices) {
                    *sample = (sin * sin_part + cos * cos_part) as f32;
                }
                (sin, cos) = (sin * turn.1 + cos * turn.0, cos * turn.1 - sin * turn.0);
            }
            made += size as u64;
            if !s.stalled(Who::Producer, at) {
                writer.write(&sent[..size * s.channels], nanos);
            }
        } else {
            let (_, size) = consumer.pop();
            if s.stalled(Who::Consumer, at) {
                continue;
            }
            let heard = &mut heard[..size * s.channels];
            let ahead = (reader.filled as f64 - reader.position) as f32;
            let need = size as f32 * reader.nominal + (reader.kernel.after() + 1) as f32;
            let headroom = ahead + (reader.ring.slots() / s.channels) as f32 - need;
            reader.read(heard, nanos);
            let total = count(&outcome.link.underruns) + count(&outcome.link.overruns);
            if total != incidents {
                incidents = total;
                outcome.last_incident = at;
            }
            if at > SETTLE {
                for frame in heard.chunks_exact(s.channels) {
                    outcome.step = outcome.step.max((frame[0] - previous[0]).abs());
                    if at > converged && previous[0] < 0.0 && frame[0] >= 0.0 {
                        let crossing = outcome.frames as f64 - f64::from(frame[0] / (frame[0] - previous[0]));
                        outcome.cycles = match outcome.cycles {
                            (_, _, 0.0) => (0, crossing, crossing),
                            (cycles, from, _) => (cycles + 1, from, crossing),
                        };
                    }
                    outcome.frames += 1;
                    previous.copy_from_slice(frame);
                    for (energy, &sample) in outcome.energy.iter_mut().zip(frame) {
                        *energy += f64::from(sample) * f64::from(sample);
                    }
                }
            } else {
                previous.copy_from_slice(&heard[heard.len() - s.channels..]);
            }
            if snapshots.peek().is_some_and(|&t| at >= t) {
                snapshots.next();
                outcome.learning.push(outcome.link.drift_ppm.load(Relaxed));
            }
            let told = f64::from(outcome.link.drift_ppm.load(Relaxed));
            let learned = if s.kind == DeviceKind::Input { told } else { -told };
            outcome.astray = outcome.astray.max(learned.abs());
            if at > 20.0 {
                outcome.mistaken = outcome.mistaken.max((learned - s.apart()).abs());
            }
            if reader.mode == Mode::Playing {
                let ratio = f64::from(reader.goal / reader.nominal - 1.0) * 1e6;
                outcome.detuned = outcome.detuned.max((ratio - s.apart()).abs());
                let fill = outcome.link.fill_frames.load(Relaxed) as f32 / reader.counters.scale;
                let deviation = fill - reader.regulator.target();
                smoothed += (deviation - smoothed) * (1.0 - (-(size as f32) / s.rate as f32).exp());
                if at > converged {
                    outcome.deviation =
                        (outcome.deviation.0.min(deviation), outcome.deviation.1.max(deviation));
                    outcome.smooth = (outcome.smooth.0.min(smoothed), outcome.smooth.1.max(smoothed));
                    outcome.headroom = outcome.headroom.min(headroom);
                    let wobble = (reader.goal / reader.nominal - 1.0 - reader.regulator.drift()).abs() * 1e6;
                    outcome.wobble = outcome.wobble.max(wobble);
                }
            }
            if next_window.is_some_and(|start| at >= start) {
                window.extend(heard.chunks_exact(s.channels).map(|frame| frame[0]));
                if window.len() >= WINDOW_FRAMES {
                    let cycles = s.tone / (f64::from(s.rate) * (1.0 + s.consumer_ppm * 1e-6));
                    outcome.distortion.push(distortion_db(&window[..WINDOW_FRAMES], cycles));
                    window.clear();
                    next_window = windows.next();
                }
            }
            outcome.cushion = reader.regulator.target();
        }
    }
    outcome
}

/// The largest step a tone of `amplitude` takes between frames, and a little room for the fades.
fn slope(tone: f64, amplitude: f64, rate: u32) -> f32 {
    (amplitude * TAU * tone / f64::from(rate)) as f32
}

fn count(counter: &AtomicU64) -> u64 {
    counter.load(Relaxed)
}

fn report(name: &str, s: &Scenario, o: &Outcome) {
    println!(
        "{name}: ppm {:+} step {:.4} (tone {:.4}) distortion {:?} dB\n    level {:?} smoothed {:?} headroom {:.0} wobble {:.1} ppm cushion {:.0} learned {:?} then {} ppm underruns {} overruns {}",
        s.producer_ppm - s.consumer_ppm,
        o.step,
        slope(s.tone, Scenario::level(0), s.rate),
        o.distortion.iter().map(|d| d.round()).collect::<Vec<_>>(),
        o.deviation,
        o.smooth,
        o.headroom,
        o.wobble,
        o.cushion,
        o.learning,
        o.link.drift_ppm.load(Relaxed),
        count(&o.link.underruns),
        count(&o.link.overruns),
    );
}

#[test]
fn clocks_apart_by_up_to_three_hundred_ppm_never_run_the_bridge_dry_or_over() {
    for ppm in [-300.0, -100.0, 0.0, 100.0, 300.0] {
        let s = Scenario::new(ppm, 300.0);
        let o = simulate(&s);
        report("drift", &s, &o);
        assert_eq!(count(&o.stream.underruns) + count(&o.stream.overruns), 0, "{ppm} ppm");
        assert_eq!(count(&o.stream.input_underruns) + count(&o.stream.input_dropped), 0, "{ppm} ppm");
        let learned = f64::from(o.link.drift_ppm.load(Relaxed));
        assert!((learned - ppm).abs() < 8.0, "{ppm} ppm learned as {learned}");
        let (low, high) = o.deviation;
        assert!(
            low > -160.0 && high < 160.0,
            "{ppm} ppm: the level strays {low}..{high} frames from the cushion"
        );
        let (low, high) = o.smooth;
        assert!(low > -40.0 && high < 40.0, "{ppm} ppm: its average strays {low}..{high} frames");
        assert!(o.headroom > 100.0, "{ppm} ppm: only {} frames to spare", o.headroom);
        assert!(o.wobble < 60.0, "{ppm} ppm: the ratio strays {} ppm", o.wobble);
    }
}

#[test]
fn the_slower_clock_may_be_either_side() {
    for (producer, consumer) in [(0.0, 250.0), (0.0, -250.0), (120.0, 220.0), (-90.0, 90.0)] {
        let s = Scenario { consumer_ppm: consumer, ..Scenario::new(producer, 240.0) };
        let o = simulate(&s);
        report("sides", &s, &o);
        assert_eq!(count(&o.stream.underruns) + count(&o.stream.overruns), 0, "{producer} {consumer}");
        let learned = f64::from(o.link.drift_ppm.load(Relaxed));
        let apart = (1.0 + producer * 1e-6) / (1.0 + consumer * 1e-6) * 1e6 - 1e6;
        assert!((learned - apart).abs() < 8.0, "{producer} {consumer} learned as {learned}, not {apart}");
    }
}

#[test]
fn what_comes_out_is_the_tone_that_went_in_without_a_jump() {
    for (ppm, tone) in [(300.0, 1000.0), (-300.0, 1000.0), (150.0, 440.0), (-200.0, 10_000.0)] {
        let s = Scenario { tone, ..Scenario::new(ppm, 200.0) };
        let o = simulate(&s);
        report("tone", &s, &o);
        let steepest = slope(tone, Scenario::level(0), s.rate);
        assert!(o.step < steepest * 1.02, "{ppm} ppm at {tone} Hz: a step of {} against {steepest}", o.step);
        assert!(!o.distortion.is_empty());
        let limit = if tone > 5000.0 { -70.0 } else { -85.0 };
        for (n, &db) in o.distortion.iter().enumerate() {
            assert!(db < limit, "{ppm} ppm at {tone} Hz: window {n} has distortion at {db} dB");
        }
    }
}

#[test]
fn periods_of_any_size_on_either_side_do_as_well() {
    for (producer, consumer) in [(128, 128), (128, 480), (480, 128), (1024, 256), (441, 512)] {
        let s = Scenario { jitter: 0.000_4, ..Scenario::new(200.0, 240.0) }.periods(&[producer], &[consumer]);
        let o = simulate(&s);
        report(&format!("periods {producer}/{consumer}"), &s, &o);
        assert_eq!(count(&o.stream.underruns) + count(&o.stream.overruns), 0, "{producer}/{consumer}");
        assert!(
            o.step < slope(s.tone, Scenario::level(0), s.rate) * 1.02,
            "{producer}/{consumer}: {}",
            o.step
        );
        assert!(o.distortion.iter().all(|&db| db < -85.0), "{producer}/{consumer}: {:?}", o.distortion);
    }
}

#[test]
fn every_channel_keeps_its_own_sound() {
    let s = Scenario { channels: 8, ..Scenario::new(-150.0, 120.0) };
    let o = simulate(&s);
    report("channels", &s, &o);
    assert_eq!(count(&o.stream.underruns) + count(&o.stream.overruns), 0);
    for channel in 1..8 {
        let ratio = (o.energy[channel] / o.energy[0]).sqrt();
        let expected = Scenario::level(channel) / Scenario::level(0);
        assert!((ratio - expected).abs() < 0.002 * expected, "channel {channel}: {ratio} for {expected}");
    }
}

#[test]
fn the_cushion_covers_the_periods_of_both_sides() {
    for (producer, consumer) in [(128, 128), (480, 480), (1024, 256)] {
        // long enough for what the sound began with over it to be given up
        let s = Scenario::new(0.0, 150.0).periods(&[producer], &[consumer]);
        let o = simulate(&s);
        let periods = (producer + consumer) as f32;
        assert!(o.cushion > periods * 1.2, "{producer}/{consumer}: {}", o.cushion);
        assert!(o.cushion < periods * 1.2 + 250.0, "{producer}/{consumer}: {}", o.cushion);
    }
}

#[test]
fn a_producer_that_goes_quiet_leaves_the_bridge_to_dry_gently() {
    let stall = Stall { who: Who::Producer, from: 30.0, to: 30.1 };
    let s = Scenario { stalls: vec![stall], ..Scenario::new(80.0, 120.0) };
    let o = simulate(&s);
    report("starved", &s, &o);
    assert_eq!(count(&o.link.underruns), 1);
    assert_eq!(count(&o.link.overruns), 0);
    // a hundred milliseconds missing is a hundred milliseconds of quiet, entered and left softly
    assert!(count(&o.stream.input_underruns) > 4000);
    assert!(o.step < slope(s.tone, Scenario::level(0), s.rate) * 1.1, "step {}", o.step);
    let (low, high) = o.smooth;
    assert!(low > -40.0 && high < 40.0, "back to the cushion: {low}..{high}");
    assert!(o.distortion.iter().all(|&db| db < -85.0), "{:?}", o.distortion);
}

#[test]
fn a_consumer_held_up_cuts_to_its_cushion_without_a_click() {
    for (from, to) in [(30.0, 30.3), (30.0, 32.0)] {
        let stall = Stall { who: Who::Consumer, from, to };
        let s = Scenario { stalls: vec![stall], ..Scenario::new(-60.0, 120.0) };
        let o = simulate(&s);
        report("held up", &s, &o);
        assert!(count(&o.link.overruns) >= 1);
        assert_eq!(count(&o.link.underruns), 0);
        assert!(o.step < slope(s.tone, Scenario::level(0), s.rate) * 1.1, "step {}", o.step);
        let (low, high) = o.smooth;
        assert!(low > -40.0 && high < 40.0, "back to the cushion: {low}..{high}");
        assert!(o.distortion.iter().all(|&db| db < -85.0), "{:?}", o.distortion);
    }
}

#[test]
fn an_output_counts_in_its_own_statistics_and_leaves_the_input_ones() {
    let stall = Stall { who: Who::Producer, from: 20.0, to: 20.1 };
    let s = Scenario { kind: DeviceKind::Output, stalls: vec![stall], ..Scenario::new(100.0, 150.0) };
    let o = simulate(&s);
    assert_eq!(count(&o.stream.underruns), 1);
    assert_eq!(count(&o.stream.input_underruns), 0);
    // the drift is the device's against the main one's: the other way round for an output
    let learned = o.link.drift_ppm.load(Relaxed);
    assert!((learned + 100).abs() < 10, "learned {learned}");
}

#[test]
fn nothing_written_is_silence() {
    let stream = Arc::new(StreamStats::default());
    let spec = Spec { channels: 2, written: RATE, read: RATE, kind: DeviceKind::Input };
    let (_writer, mut reader, _) = bridge(spec, stream.clone());
    let mut out = vec![1.0f32; 960];
    for n in 0..100 {
        reader.read(&mut out, n * 10_000_000);
        assert!(out.iter().all(|&s| s == 0.0));
    }
    assert_eq!(count(&stream.underruns), 0, "waiting for the first frames is not running dry");
}

#[test]
fn what_the_ring_cannot_hold_is_dropped_and_counted() {
    let stream = Arc::new(StreamStats::default());
    let spec = Spec { channels: 2, written: 1000, read: 1000, kind: DeviceKind::Input };
    let (mut writer, _reader, link) = bridge(spec, stream.clone());
    // a ring of a second: 1000 frames
    writer.write(&vec![0.5; 2 * 600], 1);
    writer.write(&vec![0.5; 2 * 600], 2);
    assert_eq!(count(&link.overruns), 1);
    assert_eq!(count(&stream.input_dropped), 200);
}

#[test]
fn the_filter_reads_a_constant_and_a_ramp_back_exactly() {
    // a ratio of one and nothing to correct: the output is the input, delayed
    let stream = Arc::new(StreamStats::default());
    let spec = Spec { channels: 1, written: RATE, read: RATE, kind: DeviceKind::Input };
    let (mut writer, mut reader, _) = bridge(spec, stream);
    let mut out = vec![0.0f32; 480];
    let mut heard = Vec::new();
    for period in 0..400u64 {
        writer.write(&vec![0.25; 480], period * 10_000_000);
        reader.read(&mut out, period * 10_000_000 + 3_000_000);
        heard.extend_from_slice(&out);
    }
    let settled = &heard[heard.len() - 2000..];
    assert!(settled.iter().all(|&s| (s - 0.25).abs() < 1e-6), "{:?}", &settled[..4]);
}

#[test]
fn periods_that_change_size_from_call_to_call_are_followed() {
    let s = Scenario::new(150.0, 200.0).periods(&[441, 480, 520, 480, 440], &[400, 560, 480, 480]);
    let o = simulate(&s);
    report("sizes", &s, &o);
    assert_eq!(count(&o.stream.underruns) + count(&o.stream.overruns), 0);
    assert!(o.step < slope(s.tone, Scenario::level(0), s.rate) * 1.02, "{}", o.step);
    assert!(o.distortion.iter().all(|&db| db < -85.0), "{:?}", o.distortion);
    let (low, high) = o.smooth;
    assert!(low > -40.0 && high < 40.0, "{low}..{high}");
}

#[test]
fn callbacks_late_now_and_then_make_the_cushion_larger_before_it_runs_dry() {
    let s = Scenario { spikes: [Some((17, 0.007)), Some((23, 0.006))], ..Scenario::new(100.0, 400.0) };
    let o = simulate(&s);
    report("spikes", &s, &o);
    // how late they come is seen before one is late enough to matter
    assert_eq!(count(&o.link.underruns) + count(&o.link.overruns), 0, "last at {} s", o.last_incident);
    assert!(o.cushion > 1400.0, "a cushion of {}", o.cushion);
    assert!(o.step < slope(s.tone, Scenario::level(0), s.rate) * 1.1, "{}", o.step);
}

#[test]
fn a_bridge_that_runs_dry_once_keeps_its_cushion() {
    let stall = Stall { who: Who::Producer, from: 30.0, to: 30.1 };
    let s = Scenario { stalls: vec![stall], ..Scenario::new(0.0, 120.0) };
    let o = simulate(&s);
    assert_eq!(count(&o.link.underruns), 1);
    assert!((o.cushion - 1217.0).abs() < 20.0, "{}", o.cushion);
}

#[test]
fn any_pattern_of_calls_leaves_the_bridge_standing_and_its_sound_finite() {
    for channels in [1, 2, 8] {
        let stream = Arc::new(StreamStats::default());
        let spec = Spec { channels, written: RATE, read: RATE, kind: DeviceKind::Input };
        let (mut writer, mut reader, _) = bridge(spec, stream);
        let mut noise = sim::Noise(7 + channels as u64);
        let mut roll = |most: usize| ((noise.next() + 1.0) * 0.5 * most as f64) as usize;
        let mut now = 1_000_000u64;
        let mut phase = 0.0f64;
        for call in 0..15_000 {
            // time goes by a few milliseconds, or a second, or not at all
            now += match roll(20) {
                0 => 0,
                1 => 1_000_000_000,
                n => n as u64 * 700_000,
            };
            if roll(3) > 0 {
                let frames = if roll(40) == 0 { roll(40_000) } else { roll(1200) };
                let sent: Vec<f32> = (0..frames * channels)
                    .map(|n| {
                        phase += 0.05 / channels as f64;
                        ((phase + n as f64).sin() * 0.5) as f32
                    })
                    .collect();
                writer.write(&sent, now);
            }
            if roll(5) > 0 {
                let frames = if roll(30) == 0 { roll(30_000) } else { roll(1200) };
                let mut out = vec![9.0f32; frames * channels];
                reader.read(&mut out, now);
                assert!(
                    out.iter().all(|s| s.is_finite() && s.abs() < 4.0),
                    "call {call}: {:?}",
                    &out[..4.min(out.len())]
                );
            }
            assert!(
                reader.filled <= WINDOW && reader.position >= reader.kernel.before() as f64,
                "call {call}"
            );
        }
    }
}

#[test]
fn the_rate_of_the_cards_does_not_matter() {
    for (rate, frames, seconds) in
        [(44_100, 441, 150.0), (96_000, 960, 150.0), (96_000, 256, 150.0), (192_000, 1920, 120.0)]
    {
        let s = Scenario { rate, ..Scenario::new(-180.0, seconds) }.periods(&[frames], &[frames]);
        let o = simulate(&s);
        report(&format!("rate {rate} periods {frames}"), &s, &o);
        assert_eq!(count(&o.stream.underruns) + count(&o.stream.overruns), 0, "{rate} Hz");
        assert!(o.step < slope(s.tone, Scenario::level(0), rate) * 1.02, "{rate} Hz: {}", o.step);
        assert!(o.distortion.iter().all(|&db| db < -85.0), "{rate} Hz: {:?}", o.distortion);
        let learned = f64::from(o.link.drift_ppm.load(Relaxed));
        assert!((learned + 180.0).abs() < 10.0, "{rate} Hz: learned {learned}");
    }
}

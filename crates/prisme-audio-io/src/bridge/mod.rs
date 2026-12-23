//! Audio carried from one sound card's clock to another's.
//!
//! Two cards never run at exactly the same rate, and a few parts in a hundred thousand are
//! enough to run a buffer dry or over within minutes; and some cannot even be set to the same
//! one. The [`Writer`] puts what one side produces into a lock-free ring; the [`Reader`] gives it
//! to the other side resampled by the ratio of the two rates, corrected by a few parts in a
//! million as a [`Regulator`] says, so that as much waits all along: a cushion of a few periods,
//! the delay the bridge adds. Neither side waits for the other, allocates, or takes a lock.
//!
//! What waits is counted in frames of the ring, the writer's. It is more than what the ring holds:
//! the writer's device has frames it did not give yet. The Writer tells when each of its calls
//! came, and the Regulator makes of both sides' calls how much really waits.

mod cadence;
mod kernel;
mod regulator;
#[cfg(test)]
pub(crate) mod sim;
#[cfg(test)]
mod tests;

use crate::devices::DeviceKind;
use crate::stream::StreamStats;
use kernel::Kernel;
use regulator::Regulator;
use std::sync::atomic::{AtomicI32, AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::Arc;
use std::time::Instant;

/// Time on the clock both sides of a bridge read, in nanoseconds.
pub(crate) type Nanos = u64;

/// The clock the two sides of a bridge, each on its own thread, tell the time by.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Clock {
    Real(Instant),
    /// A clock a test moves by hand.
    #[cfg(test)]
    Manual(&'static AtomicU64),
}

impl Clock {
    pub(crate) fn start() -> Self {
        Self::Real(Instant::now())
    }

    pub(crate) fn now(self) -> Nanos {
        match self {
            Self::Real(start) => start.elapsed().as_nanos() as Nanos,
            #[cfg(test)]
            Self::Manual(time) => time.load(Relaxed),
        }
    }

    /// A clock that stays at the time it is given, and the time to move it with.
    #[cfg(test)]
    pub(crate) fn manual() -> (Self, &'static AtomicU64) {
        let time: &'static AtomicU64 = Box::leak(Box::default());
        (Self::Manual(time), time)
    }
}

/// How a device other than the main one keeps up with it.
#[derive(Debug, Default)]
pub struct LinkStats {
    /// Times the bridge ran dry: it went quiet until its cushion was back.
    pub underruns: AtomicU64,
    /// Times it ran over: the sound was cut and started again from the cushion, or frames were
    /// dropped because the ring was full.
    pub overruns: AtomicU64,
    /// How much faster the device's clock runs than the main one's, in parts per million, whatever
    /// the rates they are set to (learned: it takes ten to twenty seconds).
    pub drift_ppm: AtomicI32,
    /// Frames the bridge holds between the two, at the main device's rate: the delay it adds.
    pub fill_frames: AtomicU32,
}

/// Where a bridge counts what goes wrong: in the stream's statistics, and in its own.
#[derive(Debug, Clone)]
struct Counters {
    stream: Arc<StreamStats>,
    link: Arc<LinkStats>,
    /// The device on the other end: an input feeds the main device, an output is fed by it.
    kind: DeviceKind,
    /// Frames of the main device for one of the ring: the statistics are told in the former.
    scale: f32,
}

impl Counters {
    /// The reader ran out of frames.
    fn starved(&self) {
        self.link.underruns.fetch_add(1, Relaxed);
        self.stream.underruns.fetch_add(1, Relaxed);
    }

    /// The reader gave `frames` of silence for want of any.
    fn missing(&self, frames: usize) {
        if self.kind == DeviceKind::Input {
            self.stream.input_underruns.fetch_add(frames as u64, Relaxed);
        }
    }

    /// `frames` of the ring were dropped to keep the delay down, or for want of room.
    fn overflowed(&self, frames: usize) {
        self.link.overruns.fetch_add(1, Relaxed);
        self.stream.overruns.fetch_add(1, Relaxed);
        if self.kind == DeviceKind::Input {
            let frames = (frames as f32 * self.scale).round() as u64;
            self.stream.input_dropped.fetch_add(frames, Relaxed);
        }
    }

    fn report(&self, fill: f32, drift: f32) {
        self.link.fill_frames.store((fill.max(0.0) * self.scale) as u32, Relaxed);
        // the reader reads an input faster when its clock runs faster; an output the other way
        let ppm = (drift * 1e6) as i32;
        self.link.drift_ppm.store(if self.kind == DeviceKind::Input { ppm } else { -ppm }, Relaxed);
    }
}

/// What a bridge is made for.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Spec {
    pub channels: usize,
    /// The rate of the frames written, and the one they are read at.
    pub written: u32,
    pub read: u32,
    /// The device on the other end of the bridge from the main one.
    pub kind: DeviceKind,
}

/// A bridge: its two ends, and how it is doing.
pub(crate) fn bridge(spec: Spec, stream: Arc<StreamStats>) -> (Writer, Reader, Arc<LinkStats>) {
    let channels = spec.channels.max(1);
    let (producer, consumer) = rtrb::RingBuffer::new(spec.written as usize * channels);
    let (tell, told) = rtrb::RingBuffer::new(CALLS);
    let link = Arc::new(LinkStats::default());
    let scale = match spec.kind {
        DeviceKind::Input => spec.read as f32 / spec.written as f32,
        DeviceKind::Output => 1.0,
    };
    let counters = Counters { stream, link: link.clone(), kind: spec.kind, scale };
    let writer = Writer { ring: producer, channels, calls: tell, counters: counters.clone() };
    let reader = Reader::new(consumer, told, Spec { channels, ..spec }, counters);
    (writer, reader, link)
}

/// Calls of the writer that may wait to be told: as many as in the second the ring holds, at the
/// shortest periods.
const CALLS: usize = 4096;

/// A call of the writer: when it came, and the frames it left in the ring.
#[derive(Debug, Clone, Copy)]
struct Call {
    at: Nanos,
    frames: usize,
}

/// The side of the bridge that produces: called with each period the device it belongs to makes.
pub(crate) struct Writer {
    ring: rtrb::Producer<f32>,
    channels: usize,
    calls: rtrb::Producer<Call>,
    counters: Counters,
}

impl Writer {
    /// Sends `frames` (interleaved), which came at `now`. What does not fit is dropped.
    pub(crate) fn write(&mut self, frames: &[f32], now: Nanos) {
        let channels = self.channels;
        let count = frames.len() / channels;
        if count == 0 {
            return;
        }
        let mut kept = count.min(self.ring.slots() / channels);
        // what the reader cannot be told of is not sent: it counts the frames of the ring by these
        if self.calls.push(Call { at: now, frames: kept }).is_err() {
            kept = 0;
        }
        if kept > 0 {
            // cannot fail: there is room for them
            let _ = self.ring.push_entire_slice(&frames[..kept * channels]);
        }
        if kept < count {
            self.counters.overflowed(count - kept);
        }
    }
}

/// What the reader does with the sound.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    /// Waiting for the cushion: quiet.
    Priming,
    Playing,
    /// Too much waits in the ring: fading out, to start again from the cushion.
    Leaving,
}

/// How a stretch of sound made by the reader ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum End {
    Full,
    /// The ring ran out.
    Starved,
    /// The fade out reached silence.
    Faded,
}

/// Frames of the ring read at a time, about: the window of them is small.
const BLOCK: usize = 256;
/// Frames of the ring kept at hand beside the filter's span: a block, and the ratio's reach.
const WINDOW: usize = 512;
/// How long fades last (s): too short clicks, too long is heard.
const FADE_SECONDS: f32 = 0.0025;
/// How long a sound left unfinished by a dry ring dies away over (s).
const HOLD_SECONDS: f32 = 0.0015;
const HOLD_FLOOR: f32 = 1e-4;

/// The side of the bridge that consumes: called with each period the device it belongs to asks.
pub(crate) struct Reader {
    ring: rtrb::Consumer<f32>,
    calls: rtrb::Consumer<Call>,
    counters: Counters,
    kernel: Arc<Kernel>,
    regulator: Regulator,
    channels: usize,
    /// Frames of the ring passed per frame made, the two clocks being exact.
    nominal: f32,
    /// Frames made at a time.
    block: usize,
    /// The filter's weights where a frame is read.
    weights: Vec<f32>,
    /// For each channel, the frames of the ring the filter reads from; the first `filled` are in
    /// use.
    window: Vec<Vec<f32>>,
    filled: usize,
    /// Where the next frame is read, in frames of the window.
    position: f64,
    /// Frames that left the ring.
    popped: u64,
    /// Frames of the ring passed per frame made: at the start of the period, and at its end.
    ratio: f32,
    goal: f32,
    mode: Mode,
    gain: f32,
    gain_step: f32,
    fade_step: f32,
    /// What a sound cut short by a dry ring leaves, and how much of it is still heard.
    held: Vec<f32>,
    hold: f32,
    decay: f32,
    /// The last frame given.
    last: Vec<f32>,
    /// Quiet because the ring ran dry, not for want of a first cushion.
    starving: bool,
    /// The reader cut to its cushion, and has yet to say so.
    overran: bool,
}

impl Reader {
    fn new(ring: rtrb::Consumer<f32>, calls: rtrb::Consumer<Call>, spec: Spec, counters: Counters) -> Self {
        let kernel = Kernel::between(spec.written, spec.read);
        let nominal = spec.written as f32 / spec.read as f32;
        let read = spec.read as f32;
        let before = kernel.before();
        Self {
            ring,
            calls,
            counters,
            regulator: Regulator::new(spec.written, spec.read, kernel.after() + 1),
            channels: spec.channels,
            nominal,
            block: ((BLOCK as f32 / nominal.max(1.0)) as usize).max(1),
            weights: vec![0.0; kernel.taps()],
            window: vec![vec![0.0; WINDOW + kernel.taps()]; spec.channels],
            filled: before,
            position: before as f64,
            kernel,
            popped: 0,
            ratio: nominal,
            goal: nominal,
            mode: Mode::Priming,
            gain: 0.0,
            gain_step: 0.0,
            fade_step: 1.0 / (read * FADE_SECONDS).max(1.0),
            held: vec![0.0; spec.channels],
            hold: 0.0,
            decay: (-1.0 / (read * HOLD_SECONDS)).exp(),
            last: vec![0.0; spec.channels],
            starving: false,
            overran: false,
        }
    }

    /// Fills `out` (interleaved), called at `now`: a period of the device it belongs to.
    pub(crate) fn read(&mut self, out: &mut [f32], now: Nanos) {
        let channels = self.channels;
        let frames = out.len() / channels;
        if frames == 0 {
            return;
        }
        let at = seconds(now);
        while let Ok(call) = self.calls.pop() {
            self.regulator.wrote(seconds(call.at), call.frames);
        }
        self.regulator.asked(at, frames);
        let ahead = self.filled as f64 - self.position;
        let waiting = self
            .regulator
            .waiting(at, self.popped as f64 - ahead, 0)
            .unwrap_or_else(|| ahead + (self.ring.slots() / channels) as f64);
        if self.mode == Mode::Playing {
            match self.regulator.steer(waiting) {
                Some(offset) => self.goal = self.nominal * (1.0 + offset),
                None => {
                    self.mode = Mode::Leaving;
                    self.gain_step = -self.fade_step;
                    self.overran = true;
                }
            }
        }
        self.counters.report(waiting as f32, self.regulator.drift());

        let mut ramp = (self.goal - self.ratio) / frames as f32;
        let mut done = 0;
        while done < frames {
            match self.mode {
                Mode::Priming => {
                    if self.start(at, done) {
                        ramp = 0.0;
                        continue;
                    }
                    if self.starving {
                        self.counters.missing(frames - done);
                    }
                    self.mute(&mut out[done * channels..]);
                    done = frames;
                }
                Mode::Playing | Mode::Leaving => {
                    let take = (frames - done).min(self.block);
                    let ratio = self.ratio + ramp * done as f32;
                    let (made, end) =
                        self.stream(&mut out[done * channels..(done + take) * channels], ratio, ramp);
                    done += made;
                    match end {
                        End::Full => {}
                        End::Faded => {
                            self.mode = Mode::Priming;
                            self.hold = 0.0;
                        }
                        End::Starved => self.starve(out, done, at),
                    }
                }
            }
        }
        self.ratio = self.goal;
        self.last.copy_from_slice(&out[(frames - 1) * channels..frames * channels]);
    }

    /// Starts the sound `done` frames into the call at `at`, fading in, if enough waits.
    fn start(&mut self, at: f64, done: usize) -> bool {
        let ring = self.ring.slots() / self.channels;
        let excess = self
            .regulator
            .waiting(at, self.popped as f64, done)
            .filter(|_| ring > self.kernel.after())
            .and_then(|waiting| self.regulator.begin(waiting, self.overran));
        let Some(excess) = excess else { return false };
        let excess = (excess as usize).min(ring);
        if let Ok(chunk) = self.ring.read_chunk(excess * self.channels) {
            chunk.commit_all();
            self.popped += excess as u64;
        }
        if std::mem::take(&mut self.overran) {
            self.counters.overflowed(excess);
        }
        let before = self.kernel.before();
        for lane in &mut self.window {
            lane[..before].fill(0.0);
        }
        self.filled = before;
        self.position = before as f64;
        self.mode = Mode::Playing;
        self.starving = false;
        self.gain = 0.0;
        self.gain_step = self.fade_step;
        self.ratio = self.nominal * (1.0 + self.regulator.drift());
        self.goal = self.ratio;
        true
    }

    /// The ring ran out, `done` frames into `out`, at `at`: what was playing dies away instead of
    /// stopping dead, and the cushion is to be built again.
    fn starve(&mut self, out: &[f32], done: usize, at: f64) {
        let channels = self.channels;
        if done > 0 {
            self.held.copy_from_slice(&out[(done - 1) * channels..done * channels]);
        } else {
            self.held.copy_from_slice(&self.last);
        }
        self.hold = 1.0;
        self.mode = Mode::Priming;
        self.overran = false;
        self.starving = true;
        self.regulator.stopped(at);
        self.counters.starved();
    }

    /// Fills `out` with the sound that was left dying away, or silence.
    fn mute(&mut self, out: &mut [f32]) {
        out.fill(0.0);
        self.add_held(out);
    }

    fn add_held(&mut self, out: &mut [f32]) {
        if self.hold == 0.0 {
            return;
        }
        for frame in out.chunks_exact_mut(self.channels) {
            for (sample, held) in frame.iter_mut().zip(&self.held) {
                *sample += held * self.hold;
            }
            self.hold *= self.decay;
            if self.hold < HOLD_FLOOR {
                self.hold = 0.0;
                return;
            }
        }
    }

    /// Makes up to `out`'s frames from the ring, the ratio going by `ramp` for each. How many it
    /// made, and why not all.
    fn stream(&mut self, out: &mut [f32], ratio: f32, ramp: f32) -> (usize, End) {
        let channels = self.channels;
        let take = out.len() / channels;
        let (before, after) = (self.kernel.before(), self.kernel.after());
        let farthest = ratio.max(ratio + ramp * take as f32);
        self.pull((self.position + take as f64 * f64::from(farthest)) as usize + after + 1);
        let (mut ratio, mut made) = (ratio, 0);
        while made < take {
            let at = self.position as usize;
            if at + after >= self.filled {
                break;
            }
            self.kernel.weights((self.position - at as f64) as f32, &mut self.weights);
            let frame = &mut out[made * channels..(made + 1) * channels];
            for (sample, lane) in frame.iter_mut().zip(&self.window) {
                *sample = dot(&lane[at - before..at + after + 1], &self.weights);
            }
            ratio += ramp;
            self.position += f64::from(ratio);
            made += 1;
        }
        self.slide();
        let (kept, faded) = self.fade(out, made);
        self.add_held(&mut out[..kept * channels]);
        let end = match (faded, kept < take) {
            (true, _) => End::Faded,
            (false, true) => End::Starved,
            (false, false) => End::Full,
        };
        (kept, end)
    }

    /// Brings the window up to `upto` frames from the ring, as far as the ring goes.
    fn pull(&mut self, upto: usize) {
        let channels = self.channels;
        let room = WINDOW + self.kernel.taps() - self.filled;
        let want = upto.saturating_sub(self.filled).min(self.ring.slots() / channels).min(room);
        if want == 0 {
            return;
        }
        if let Ok(chunk) = self.ring.read_chunk(want * channels) {
            let (first, second) = chunk.as_slices();
            for (channel, lane) in self.window.iter_mut().enumerate() {
                let (head, tail) = lane[self.filled..self.filled + want].split_at_mut(first.len() / channels);
                for (part, frames) in [(head, first), (tail, second)] {
                    for (sample, frame) in part.iter_mut().zip(frames.chunks_exact(channels)) {
                        *sample = frame[channel];
                    }
                }
            }
            chunk.commit_all();
            self.filled += want;
            self.popped += want as u64;
        }
    }

    /// Drops the frames of the window that are behind the filter.
    fn slide(&mut self) {
        let behind = (self.position as usize).saturating_sub(self.kernel.before());
        if behind == 0 {
            return;
        }
        for lane in &mut self.window {
            lane.copy_within(behind..self.filled, 0);
        }
        self.filled -= behind;
        self.position -= behind as f64;
    }

    /// Applies the fade to the first `made` frames of `out`: how many of them stand, and whether
    /// the fade out ended on them.
    fn fade(&mut self, out: &mut [f32], made: usize) -> (usize, bool) {
        if self.gain == 1.0 && self.gain_step == 0.0 {
            return (made, false);
        }
        for (n, frame) in out[..made * self.channels].chunks_exact_mut(self.channels).enumerate() {
            let gain = self.gain;
            for sample in frame {
                *sample *= gain;
            }
            self.gain = (gain + self.gain_step).clamp(0.0, 1.0);
            if self.gain == 1.0 {
                self.gain_step = 0.0;
            } else if self.gain == 0.0 && self.gain_step < 0.0 {
                return (n + 1, true);
            }
        }
        (made, false)
    }
}

/// `time` in seconds.
fn seconds(time: Nanos) -> f64 {
    time as f64 * 1e-9
}

/// The sum of `samples`, as many as four or a multiple of it, each by its weight.
#[inline]
fn dot(samples: &[f32], weights: &[f32]) -> f32 {
    let mut sums = [0.0f32; 4];
    for (samples, weights) in samples.chunks_exact(4).zip(weights.chunks_exact(4)) {
        for ((sum, &sample), &weight) in sums.iter_mut().zip(samples).zip(weights) {
            *sum += weight * sample;
        }
    }
    (sums[0] + sums[1]) + (sums[2] + sums[3])
}

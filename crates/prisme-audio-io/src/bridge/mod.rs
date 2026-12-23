//! Audio carried from one sound card's clock to another's.
//!
//! Two cards never run at exactly the same rate, and a few parts in a hundred thousand are
//! enough to run a buffer dry or over within minutes. The [`Writer`] puts what one side
//! produces into a lock-free ring; the [`Reader`] gives it to the other side resampled by a
//! ratio close to one, which a [`Regulator`] keeps so that the ring stays at the same level
//! (a cushion of a few periods, the delay the bridge adds). Neither side waits for the other,
//! allocates, or takes a lock.
//!
//! The level is not the ring's: the other side's period makes it jump by a period at once.
//! The Writer says when it last wrote, and the Reader counts the frames that would have come
//! since if the other side's clock ran smoothly, which is what its ratio follows.

mod kernel;
mod regulator;
#[cfg(test)]
pub(crate) mod sim;
#[cfg(test)]
mod tests;

use crate::devices::DeviceKind;
use crate::stream::StreamStats;
use kernel::{Kernel, AFTER, BEFORE, TAPS};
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
    /// How much faster the device's clock runs than the main one's, in parts per million
    /// (learned: it takes a few tens of seconds).
    pub drift_ppm: AtomicI32,
    /// Frames the bridge holds between the two: the delay it adds.
    pub fill_frames: AtomicU32,
}

/// Where a bridge counts what goes wrong: in the stream's statistics, and in its own.
#[derive(Debug, Clone)]
struct Counters {
    stream: Arc<StreamStats>,
    link: Arc<LinkStats>,
    /// The device on the other end: an input feeds the main device, an output is fed by it.
    kind: DeviceKind,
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

    /// `frames` were dropped to keep the delay down, or for want of room.
    fn overflowed(&self, frames: usize) {
        self.link.overruns.fetch_add(1, Relaxed);
        self.stream.overruns.fetch_add(1, Relaxed);
        if self.kind == DeviceKind::Input {
            self.stream.input_dropped.fetch_add(frames as u64, Relaxed);
        }
    }

    fn report(&self, fill: f32, drift: f32) {
        self.link.fill_frames.store(fill.max(0.0) as u32, Relaxed);
        // the reader reads an input faster when its clock runs faster; an output the other way
        let ppm = (drift * 1e6) as i32;
        self.link.drift_ppm.store(if self.kind == DeviceKind::Input { ppm } else { -ppm }, Relaxed);
    }
}

/// What the writer tells the reader, besides the frames.
#[derive(Debug, Default)]
struct Shared {
    /// When the last write came, plus one (zero before any).
    stamp: AtomicU64,
    /// Frames of the largest of the latest writes.
    burst: AtomicU32,
}

/// What a bridge is made for.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Spec {
    pub channels: usize,
    pub sample_rate: u32,
    /// The device on the other end of the bridge from the main one.
    pub kind: DeviceKind,
}

/// A bridge: its two ends, and how it is doing.
pub(crate) fn bridge(spec: Spec, stream: Arc<StreamStats>) -> (Writer, Reader, Arc<LinkStats>) {
    let channels = spec.channels.max(1);
    let (producer, consumer) = rtrb::RingBuffer::new(spec.sample_rate as usize * channels);
    let shared = Arc::new(Shared::default());
    let link = Arc::new(LinkStats::default());
    let counters = Counters { stream, link: link.clone(), kind: spec.kind };
    let writer =
        Writer { ring: producer, channels, shared: shared.clone(), counters: counters.clone(), burst: 0.0 };
    let reader = Reader::new(consumer, channels, spec.sample_rate as f32, shared, counters);
    (writer, reader, link)
}

/// How much of what a peak held lets go of it at each new value.
const RELEASE: f32 = 0.02;

/// `held`, which rises to `value` at once and falls to it slowly.
fn peak_hold(held: f32, value: f32) -> f32 {
    if value >= held {
        value
    } else {
        held + (value - held) * RELEASE
    }
}

/// The side of the bridge that produces: called with each period the device it belongs to makes.
pub(crate) struct Writer {
    ring: rtrb::Producer<f32>,
    channels: usize,
    shared: Arc<Shared>,
    counters: Counters,
    burst: f32,
}

impl Writer {
    /// Sends `frames` (interleaved), which came at `now`. What does not fit is dropped.
    pub(crate) fn write(&mut self, frames: &[f32], now: Nanos) {
        let channels = self.channels;
        let count = frames.len() / channels;
        if count == 0 {
            return;
        }
        self.burst = peak_hold(self.burst, count as f32);
        self.shared.burst.store(self.burst.ceil() as u32, Relaxed);
        // before the frames: a reader that sees them sees when they came
        self.shared.stamp.store(now + 1, Relaxed);
        let kept = count.min(self.ring.slots() / channels);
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

/// Frames made at a time: the window of input they read is small.
const BLOCK: usize = 256;
/// Frames of input kept at hand: a block, the ratio's reach, and the filter's span.
const WINDOW: usize = 512;
/// How long fades last (s): too short clicks, too long is heard.
const FADE_SECONDS: f32 = 0.0025;
/// How long a sound left unfinished by a dry ring dies away over (s).
const HOLD_SECONDS: f32 = 0.0015;
const HOLD_FLOOR: f32 = 1e-4;
/// The cushion's margin over the periods it covers, as a part of them, and at least this
/// long (s): callbacks do not come exactly on time.
const MARGIN: f32 = 0.25;
const MARGIN_SECONDS: f32 = 0.003;
/// The ring may hold this much more than the cushion, or a period of each side, before the
/// reader cuts to the cushion (s).
const LIMIT_SECONDS: f32 = 0.01;
/// Periods longer than this are a glitch, not what the cushion is for (s).
const LONGEST_PERIOD_SECONDS: f32 = 0.1;
/// How long the cushion takes to follow the periods (s).
const CUSHION_SECONDS: f32 = 2.0;
/// A ring that runs dry again within this long of the last time has a cushion too small for
/// the jitter of the callbacks: it is made larger each time, up to this much (s).
const REPEAT_SECONDS: f32 = 120.0;
const MAX_EXTRA_SECONDS: f32 = 0.05;
/// The most the ratio differs from one by.
const MAX_OFFSET: f32 = 0.01;

/// The side of the bridge that consumes: called with each period the device it belongs to asks.
pub(crate) struct Reader {
    ring: rtrb::Consumer<f32>,
    shared: Arc<Shared>,
    counters: Counters,
    kernel: &'static Kernel,
    regulator: Regulator,
    channels: usize,
    rate: f32,
    /// Input frames the filter reads from; the first `filled` are in use.
    window: Vec<f32>,
    filled: usize,
    /// Where the next frame is read, in frames of the window.
    position: f64,
    /// Input frames passed per frame made: at the start of the period, and at its end.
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
    /// The cushion the ring is kept at, and what a ring that runs dry again and again added.
    target: f32,
    extra: f32,
    last_starved: Option<Nanos>,
    /// Quiet because the ring ran dry, not for want of a first cushion.
    starving: bool,
    /// The largest of the latest reads (frames).
    block: f32,
    /// The reader cut to its cushion, and has yet to say so.
    overran: bool,
    last_call: Option<Nanos>,
}

impl Reader {
    fn new(
        ring: rtrb::Consumer<f32>,
        channels: usize,
        rate: f32,
        shared: Arc<Shared>,
        counters: Counters,
    ) -> Self {
        Self {
            ring,
            shared,
            counters,
            kernel: Kernel::shared(),
            regulator: Regulator::new(rate),
            channels,
            rate,
            window: vec![0.0; WINDOW * channels],
            filled: BEFORE,
            position: BEFORE as f64,
            ratio: 1.0,
            goal: 1.0,
            mode: Mode::Priming,
            gain: 0.0,
            gain_step: 0.0,
            fade_step: 1.0 / (rate * FADE_SECONDS).max(1.0),
            held: vec![0.0; channels],
            hold: 0.0,
            decay: (-1.0 / (rate * HOLD_SECONDS)).exp(),
            last: vec![0.0; channels],
            target: 0.0,
            extra: 0.0,
            last_starved: None,
            starving: false,
            block: 0.0,
            overran: false,
            last_call: None,
        }
    }

    /// Fills `out` (interleaved), called at `now`: a period of the device it belongs to.
    pub(crate) fn read(&mut self, out: &mut [f32], now: Nanos) {
        let channels = self.channels;
        let frames = out.len() / channels;
        if frames == 0 {
            return;
        }
        let elapsed = self.elapsed(now);
        self.block = peak_hold(self.block, frames as f32);
        let (ring, inflight) = self.waiting(now);
        let fill = (self.filled as f64 - self.position) as f32 + ring as f32 + inflight;
        if self.mode == Mode::Playing {
            self.steer(fill, elapsed);
        }
        self.counters.report(fill, self.regulator.drift());

        let mut ramp = (self.goal - self.ratio) / frames as f32;
        let (mut done, mut restarted) = (0, false);
        while done < frames {
            match self.mode {
                Mode::Priming if !restarted && self.ready(now) => {
                    restarted = true;
                    self.restart(now);
                    ramp = 0.0;
                }
                Mode::Priming => {
                    if self.starving {
                        self.counters.missing(frames - done);
                    }
                    self.mute(&mut out[done * channels..]);
                    done = frames;
                }
                Mode::Playing | Mode::Leaving => {
                    let take = (frames - done).min(BLOCK);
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
                        End::Starved => self.starve(out, done, now),
                    }
                }
            }
        }
        self.ratio = self.goal;
        self.last.copy_from_slice(&out[(frames - 1) * channels..frames * channels]);
    }

    /// Seconds since the last call.
    fn elapsed(&mut self, now: Nanos) -> f32 {
        let seconds = self.last_call.map_or(0.0, |before| now.saturating_sub(before) as f32 * 1e-9);
        self.last_call = Some(now);
        seconds
    }

    /// The frames in the ring, and those the writer's side has made since it wrote, if its clock
    /// ran smoothly: it comes by periods, and has not given the last one yet.
    fn waiting(&self, now: Nanos) -> (usize, f32) {
        let ring = self.ring.slots() / self.channels;
        let inflight = match self.shared.stamp.load(Relaxed) {
            0 => 0.0,
            stamp => {
                let since = now.saturating_sub(stamp - 1) as f32 * 1e-9;
                (since * self.rate).min(self.burst())
            }
        };
        (ring, inflight)
    }

    /// The largest of the writer's latest writes (frames).
    fn burst(&self) -> f32 {
        (self.shared.burst.load(Relaxed) as f32).min(self.rate * LONGEST_PERIOD_SECONDS)
    }

    /// What one period of each side holds (frames).
    fn span(&self) -> f32 {
        self.burst() + self.block.min(self.rate * LONGEST_PERIOD_SECONDS)
    }

    /// The cushion the ring needs: the other side's whole period may be missing at the instant
    /// this side reads its own, plus the filter's reach, plus what callbacks being late takes.
    fn wanted(&self) -> f32 {
        let span = self.span();
        span + (span * MARGIN).max(self.rate * MARGIN_SECONDS) + self.extra + (AFTER + 1) as f32
    }

    /// How much more than its cushion the ring may hold before the sound is cut.
    fn limit(&self) -> f32 {
        self.span().max(self.rate * LIMIT_SECONDS)
    }

    /// Whether the ring holds the cushion, for the sound to start.
    fn ready(&self, now: Nanos) -> bool {
        let (ring, inflight) = self.waiting(now);
        ring > AFTER && ring as f32 + inflight >= self.wanted()
    }

    /// Follows the periods with the cushion, and the level with the ratio; cuts the sound if too
    /// much waits.
    fn steer(&mut self, fill: f32, elapsed: f32) {
        self.target += (self.wanted() - self.target) * (1.0 - (-elapsed / CUSHION_SECONDS).exp());
        let error = fill - self.target;
        if error > self.limit() {
            self.mode = Mode::Leaving;
            self.gain_step = -self.fade_step;
            self.overran = true;
        } else {
            let offset = self.regulator.update(error, elapsed).clamp(-MAX_OFFSET, MAX_OFFSET);
            self.goal = 1.0 + offset;
        }
    }

    /// Starts the sound from the cushion, fading in: what waits beyond it is older than it allows.
    fn restart(&mut self, now: Nanos) {
        let (ring, inflight) = self.waiting(now);
        self.target = self.wanted();
        let excess = ((ring as f32 + inflight - self.target).max(0.0) as usize).min(ring);
        if let Ok(chunk) = self.ring.read_chunk(excess * self.channels) {
            chunk.commit_all();
        }
        if std::mem::take(&mut self.overran) {
            self.counters.overflowed(excess);
        }
        self.window[..BEFORE * self.channels].fill(0.0);
        self.filled = BEFORE;
        self.position = BEFORE as f64;
        self.mode = Mode::Playing;
        self.starving = false;
        self.gain = 0.0;
        self.gain_step = self.fade_step;
        self.regulator.restart();
        self.ratio = 1.0 + self.regulator.drift();
        self.goal = self.ratio;
        self.last_call = Some(now);
    }

    /// The ring ran out, `done` frames into `out`, at `now`: what was playing dies away instead of
    /// stopping dead, and the cushion is to be built again, larger if this keeps happening.
    fn starve(&mut self, out: &[f32], done: usize, now: Nanos) {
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
        let repeated =
            self.last_starved.is_some_and(|before| now.saturating_sub(before) as f32 * 1e-9 < REPEAT_SECONDS);
        self.extra = if repeated {
            (self.extra + self.span() * 0.5 + self.rate * 0.002).min(self.rate * MAX_EXTRA_SECONDS)
        } else {
            0.0
        };
        self.last_starved = Some(now);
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

    /// Makes up to `out`'s frames from the input, the ratio going by `ramp` for each. How many it
    /// made, and why not all.
    fn stream(&mut self, out: &mut [f32], ratio: f32, ramp: f32) -> (usize, End) {
        let channels = self.channels;
        let take = out.len() / channels;
        let farthest = ratio.max(ratio + ramp * take as f32);
        self.pull((self.position + take as f64 * f64::from(farthest)) as usize + AFTER + 1);
        let mut weights = [0.0f32; TAPS];
        let (mut ratio, mut made) = (ratio, 0);
        while made < take {
            let at = self.position as usize;
            if at + AFTER >= self.filled {
                break;
            }
            self.kernel.weights((self.position - at as f64) as f32, &mut weights);
            let span = &self.window[(at - BEFORE) * channels..(at + AFTER + 1) * channels];
            for (channel, sample) in out[made * channels..(made + 1) * channels].iter_mut().enumerate() {
                *sample = dot(span, channel, channels, &weights);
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
        let want =
            upto.saturating_sub(self.filled).min(self.ring.slots() / self.channels).min(WINDOW - self.filled);
        if want == 0 {
            return;
        }
        let channels = self.channels;
        if let Ok(chunk) = self.ring.read_chunk(want * channels) {
            let (first, second) = chunk.as_slices();
            let at = self.filled * channels;
            self.window[at..at + first.len()].copy_from_slice(first);
            self.window[at + first.len()..at + first.len() + second.len()].copy_from_slice(second);
            chunk.commit_all();
            self.filled += want;
        }
    }

    /// Drops the frames of the window that are behind the filter.
    fn slide(&mut self) {
        let behind = (self.position as usize).saturating_sub(BEFORE);
        if behind == 0 {
            return;
        }
        let channels = self.channels;
        self.window.copy_within(behind * channels..self.filled * channels, 0);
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

/// The weighted sum of the `TAPS` frames of `span` for `channel`.
#[inline]
fn dot(span: &[f32], channel: usize, channels: usize, weights: &[f32; TAPS]) -> f32 {
    let mut sums = [0.0f32; 4];
    for (group, weights) in weights.chunks_exact(4).enumerate() {
        for (sum, (lane, &weight)) in sums.iter_mut().zip(weights.iter().enumerate()) {
            *sum += weight * span[((group * 4 + lane) * channels) + channel];
        }
    }
    (sums[0] + sums[1]) + (sums[2] + sums[3])
}

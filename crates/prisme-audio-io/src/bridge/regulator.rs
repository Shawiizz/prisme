//! Follows the two clocks of a bridge: how much waits between them, how much should, and how much
//! faster than its nominal rate it is to be read.
//!
//! What waits jumps by a period at every call, and by twice that when a device skips one or brings
//! two at once. A loop that takes the difference of the clocks from it chases those jumps, and
//! ends up ten times farther than two clocks ever are. So the clocks come first, by themselves:
//! once a second, each side's calls tell where its clock is ([`Cadence`]), and how far one is from
//! the other goes along a straight line, whose slope is their difference. What waits is read off
//! that line, without the jumps, and brought back gently to where it should be.

use super::cadence::{Cadence, Role};

/// How long a look at the calls lasts (s), and one that the sound waits for.
const LOOK: f64 = 1.0;
const SHORT_LOOK: f64 = 0.1;
/// The calls of each side it takes at least.
const LEAST_CALLS: usize = 4;
/// A reader that has not called for this long (s), or for this many periods, was held up: what
/// waits is to be looked at again at once.
const HELD_UP: f64 = 0.1;
const HELD_UP_PERIODS: f64 = 3.0;
/// The most two clocks are taken to differ by (ratio): 0.3 %.
const MAX_DRIFT: f64 = 3e-3;
/// What waits is brought to what should over this long (s), but no faster than this (ratio), a
/// pitch change nobody hears.
const PULL_SECONDS: f64 = 10.0;
const PULL: f64 = 5e-4;
/// What a cushion has to spare is given up no faster than this (ratio).
const GLIDE: f64 = 2.5e-4;
/// The fastest the ratio changes (per second): 100 ppm.
const MAX_SLEW: f64 = 1e-4;
/// A longer wait between two calls is a stall, not time passing in the loop (s).
const LONGEST_STEP: f64 = 0.25;
/// The cushion's margin over how far the calls stray, as a part of it, and at least this long
/// (s): the next one may stray farther.
const MARGIN: f64 = 0.1;
const MARGIN_SECONDS: f64 = 0.0025;
/// More than should waiting by as much as the calls stray, or this (s), is too much: it is cut.
const LIMIT_SECONDS: f64 = 0.02;
/// What a sound begins with over its cushion is a period of the writer, up to this long (s): how
/// late its device can be is only known once it was. It is kept until the calls have been followed
/// for this long (s).
const LONGEST_SPARE: f64 = 0.025;
const FOLLOWED: f64 = 60.0;

pub(super) struct Regulator {
    writer: Cadence,
    reader: Cadence,
    /// Frames written for one read, the two clocks being exact.
    nominal: f64,
    /// Frames of the ring the filter needs past the one it reads.
    reach: f64,
    /// When the look under way began, and how long it is to last.
    since: f64,
    lasts: f64,
    apart: Line,
    /// The line tells what waits: the sound has not stopped since the last look.
    known: bool,
    /// When the first look ended.
    met: Option<f64>,
    last_call: Option<f64>,
    elapsed: f64,
    /// Frames the reader had asked for before its last call.
    asked: f64,
    /// What should wait: the cushion, and what the sound has to spare.
    target: f64,
    /// What the ratio differs from the nominal one by now.
    applied: f64,
}

impl Regulator {
    pub(super) fn new(written: u32, read: u32, reach: usize) -> Self {
        let (written, read) = (f64::from(written), f64::from(read));
        Self {
            writer: Cadence::new(Role::Writer, written),
            reader: Cadence::new(Role::Reader, read),
            nominal: written / read,
            reach: reach as f64,
            since: 0.0,
            lasts: SHORT_LOOK,
            apart: Line::new(written),
            known: false,
            met: None,
            last_call: None,
            elapsed: 0.0,
            asked: 0.0,
            target: 0.0,
            applied: 0.0,
        }
    }

    /// The writer wrote `frames` at `at` (s).
    pub(super) fn wrote(&mut self, at: f64, frames: usize) {
        self.writer.call(at, frames, self.since);
    }

    /// The reader asks for `frames` at `at`, all that was written before being told.
    pub(super) fn asked(&mut self, at: f64, frames: usize) {
        let since = self.last_call.replace(at).map(|last| at - last);
        self.elapsed = since.unwrap_or(0.0).min(LONGEST_STEP);
        let longest = HELD_UP.max(HELD_UP_PERIODS * frames as f64 / self.reader.rate());
        if since.is_none_or(|since| since > longest) {
            self.look(at, SHORT_LOOK);
        } else if self.writer.calls() == 0 {
            self.look(at, self.lasts);
        }
        self.asked = self.reader.count();
        self.reader.call(at, frames, self.since);
        let seen = self.writer.calls().min(self.reader.calls());
        if seen >= LEAST_CALLS && at - self.since >= self.lasts {
            let middle = (self.since + at) / 2.0;
            self.apart.add(middle, self.writer.close(at) - self.nominal * self.reader.close(at));
            self.known = true;
            self.met.get_or_insert(at);
            self.look(at, LOOK);
        }
    }

    fn look(&mut self, since: f64, lasts: f64) {
        self.writer.look();
        self.reader.look();
        (self.since, self.lasts) = (since, lasts);
    }

    /// The frames that wait at `at`, `taken` of those written having been read and `made` frames of the
    /// reader's last call: those in the ring, and those the writer's device has but did not give yet.
    /// `None` until the calls were looked at.
    pub(super) fn waiting(&self, at: f64, taken: f64, made: usize) -> Option<f64> {
        let asked = self.asked + made as f64;
        self.known.then(|| self.apart.at(at) - (taken - self.nominal * asked))
    }

    /// The frames that should wait, for the calls of both sides to find what they ask for however
    /// they fall, and the filter what it reads ahead.
    fn cushion(&self) -> f64 {
        let span = self.span();
        span + (span * MARGIN).max(self.writer.rate() * MARGIN_SECONDS) + self.reach
    }

    /// How far the calls of both sides stray from their clocks.
    fn span(&self) -> f64 {
        self.writer.stray() + self.nominal * self.reader.stray()
    }

    /// Begins the sound if enough waits: how many frames of it are too old to be played. One
    /// that was `cut` for waiting too long begins with nothing to spare.
    pub(super) fn begin(&mut self, waiting: f64, cut: bool) -> Option<f64> {
        let spare = if cut { 0.0 } else { self.writer.usual().min(self.writer.rate() * LONGEST_SPARE) };
        let target = self.cushion() + spare;
        (waiting >= target).then(|| {
            self.target = target;
            self.applied = self.apart.drift();
            waiting - target
        })
    }

    /// What the ratio should differ from the nominal one by, `waiting` frames waiting; `None` if
    /// they are too many: the sound is to be cut.
    pub(super) fn steer(&mut self, waiting: f64) -> Option<f32> {
        let (rate, cushion) = (self.writer.rate(), self.cushion());
        let pull = |frames: f64| frames / (rate * PULL_SECONDS);
        let followed = self.last_call.zip(self.met).is_some_and(|(at, met)| at - met > FOLLOWED);
        let given_up = if followed { pull(self.target - cushion).clamp(0.0, GLIDE) } else { 0.0 };
        self.target = cushion.max(self.target - given_up * rate * self.elapsed);
        let error = waiting - self.target;
        if error > self.span().max(rate * LIMIT_SECONDS) {
            return None;
        }
        let wanted = self.apart.drift() + (pull(error) + given_up).clamp(-PULL, PULL);
        let step = MAX_SLEW * self.elapsed;
        self.applied += (wanted - self.applied).clamp(-step, step);
        Some(self.applied as f32)
    }

    /// The sound stopped for want of frames: what waits is to be looked at again before it goes on.
    pub(super) fn stopped(&mut self, at: f64) {
        self.known = false;
        self.look(at, SHORT_LOOK);
    }

    /// The frames that should wait now.
    #[cfg(test)]
    pub(super) fn target(&self) -> f32 {
        self.target as f32
    }

    /// How much faster than the reader's the writer's clock runs, as far as learned.
    pub(super) fn drift(&self) -> f32 {
        self.apart.drift() as f32
    }
}

/// Figures the line goes by: each weighs less than the next, by one in this many.
const FIGURES: f64 = 30.0;
/// How far two clocks are apart, commonly (ratio), and how wrong a figure is (s): what a slope is
/// weighed against while the figures are few.
const COMMON_DRIFT: f64 = 1e-4;
const FIGURE_ERROR: f64 = 2.5e-4;
/// A figure this far from the line (s) is not a clock's doing: frames were lost, or a device
/// stopped.
const JUMP: f64 = 0.003;

/// The straight line two clocks draw apart along: the frames one counted more than the other,
/// against the time.
struct Line {
    rate: f64,
    /// When the last figure came: the sums below are of times counted from it, and of counts from
    /// `base`.
    last: Option<f64>,
    base: f64,
    weight: f64,
    times: f64,
    counts: f64,
    squares: f64,
    products: f64,
    /// Where the line is at the last figure, from `base`, and what it gains in a second.
    height: f64,
    slope: f64,
}

impl Line {
    fn new(rate: f64) -> Self {
        Self {
            rate,
            last: None,
            base: 0.0,
            weight: 0.0,
            times: 0.0,
            counts: 0.0,
            squares: 0.0,
            products: 0.0,
            height: 0.0,
            slope: 0.0,
        }
    }

    fn at(&self, at: f64) -> f64 {
        self.base + self.height + self.slope * (at - self.last.unwrap_or(at))
    }

    fn drift(&self) -> f64 {
        (self.slope / self.rate).clamp(-MAX_DRIFT, MAX_DRIFT)
    }

    /// Takes a figure: at `at`, one clock had counted `count` more than the other.
    fn add(&mut self, at: f64, count: f64) {
        let Some(last) = self.last.replace(at) else {
            (self.base, self.weight) = (count, 1.0);
            return;
        };
        let mut step = at - last;
        let off = count - (self.base + self.height + self.slope * step);
        if off.abs() > JUMP * self.rate {
            // the line goes on from the figure, as if it was the next one
            step = step.min(LOOK);
            self.base = count - self.height - self.slope * step;
        }
        self.squares += step * (step * self.weight - 2.0 * self.times);
        self.products -= step * self.counts;
        self.times -= step * self.weight;
        let kept = 1.0 - 1.0 / FIGURES;
        self.weight = self.weight * kept + 1.0;
        self.times *= kept;
        self.counts = self.counts * kept + count - self.base;
        self.squares *= kept;
        self.products *= kept;
        let (time, height) = (self.times / self.weight, self.counts / self.weight);
        let doubt = (FIGURE_ERROR / COMMON_DRIFT).powi(2);
        self.slope = (self.products - self.times * height) / (self.squares - self.times * time + doubt);
        self.height = height - self.slope * time;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f64 = 48_000.0;

    /// Frames that go through a ring, by periods of 10 ms, from a clock to another.
    struct Counts {
        regulator: Regulator,
        /// The time between two calls of the writer (s), and when the next of each side is.
        period: f64,
        write: f64,
        read: f64,
        taken: f64,
        playing: bool,
    }

    impl Counts {
        /// The writer's clock runs `ppm` faster than the reader's.
        fn new(ppm: f64) -> Self {
            Self {
                regulator: Regulator::new(48_000, 48_000, 17),
                period: 0.01 / (1.0 + ppm * 1e-6),
                write: 0.003,
                read: 0.01,
                taken: 0.0,
                playing: false,
            }
        }

        /// The reader's next call, after those of the writer before it: what the ratio is then off by.
        fn call(&mut self) -> Option<f32> {
            let at = self.read;
            self.read += 0.01;
            while self.write <= at {
                self.regulator.wrote(self.write, 480);
                self.write += self.period;
            }
            self.regulator.asked(at, 480);
            if !self.playing {
                self.taken += self.regulator.begin(self.regulator.waiting(at, self.taken, 0)?, false)?;
                self.playing = true;
            }
            let offset = self.regulator.steer(self.regulator.waiting(at, self.taken, 0)?)?;
            self.taken += 480.0 * (1.0 + f64::from(offset));
            Some(offset)
        }

        fn run(&mut self, seconds: f64) {
            for _ in 0..(seconds * 100.0) as usize {
                self.call();
            }
        }

        /// How far what waits is from where it should be, just after a call.
        fn off(&self) -> f64 {
            let at = self.read - 0.01;
            self.regulator.waiting(at, self.taken, 480).unwrap() - self.regulator.target
        }

        fn learned(&self) -> f64 {
            f64::from(self.regulator.drift()) * 1e6
        }
    }

    #[test]
    fn it_learns_the_difference_of_the_clocks_and_keeps_what_waits_where_it_should_be() {
        for ppm in [-300.0, -100.0, 0.0, 40.0, 300.0] {
            let mut counts = Counts::new(ppm);
            counts.run(20.0);
            assert!((counts.learned() - ppm).abs() < 5.0, "{ppm} ppm: {} after 20 s", counts.learned());
            counts.run(100.0);
            assert!((counts.learned() - ppm).abs() < 0.5, "{ppm} ppm: {}", counts.learned());
            assert!(counts.off().abs() < 1.0, "{ppm} ppm: {} frames off", counts.off());
        }
    }

    #[test]
    fn what_waits_being_far_from_where_it_should_is_not_taken_for_the_clocks_doing() {
        for off in [720.0, -720.0] {
            let mut counts = Counts::new(20.0);
            counts.run(60.0);
            // 15 ms too much, or too little
            counts.taken -= off;
            for _ in 0..12_000 {
                let offset = counts.call().expect("not so much that it is cut");
                assert!((counts.learned() - 20.0).abs() < 1.0, "{off} frames off: {} ppm", counts.learned());
                assert!(offset.abs() < 6e-4, "{off} frames off: a ratio off by {offset}");
            }
            assert!(counts.off().abs() < 5.0, "{} frames of {off} left", counts.off());
        }
    }

    #[test]
    fn a_reader_held_up_leaves_the_clocks_as_far_apart_as_they_were_and_too_much_is_cut() {
        let mut counts = Counts::new(-150.0);
        counts.run(60.0);
        counts.read += 0.15;
        let cut = (0..100).find(|_| counts.call().is_none());
        assert!(cut.is_some_and(|calls| calls < 20), "cut after {cut:?} calls");
        assert!((counts.learned() + 150.0).abs() < 1.0, "{} ppm", counts.learned());
        // the 150 ms, and the period the last call left
        assert!((counts.off() - 7200.0 - 480.0).abs() < 30.0, "{} frames too many", counts.off());
    }

    #[test]
    fn a_sound_has_a_period_to_spare_for_a_minute_then_gives_it_up_little_by_little() {
        let mut counts = Counts::new(0.0);
        counts.run(FOLLOWED);
        let spare = |counts: &Counts| counts.regulator.target - counts.regulator.cushion();
        assert!((spare(&counts) - 480.0).abs() < 1.0, "{} frames: a period of the writer", spare(&counts));
        let fastest = (0..1000).filter_map(|_| counts.call()).fold(0.0, f32::max);
        assert!((2.4e-4..3e-4).contains(&fastest), "{fastest}");
        counts.run(80.0);
        assert!(spare(&counts) < 5.0, "{} frames left", spare(&counts));
    }

    #[test]
    fn a_stall_is_not_time_passing() {
        let mut counts = Counts::new(0.0);
        counts.run(60.0);
        let before = counts.regulator.applied;
        counts.regulator.asked(counts.read + 3.0, 480);
        counts.regulator.steer(counts.regulator.target - 400.0);
        let step = (counts.regulator.applied - before).abs();
        assert!(step <= MAX_SLEW * LONGEST_STEP * 1.001, "the ratio moved by {step}");
    }

    #[test]
    fn a_line_goes_through_its_figures_and_over_a_jump_of_them() {
        let mut line = Line::new(RATE);
        for n in 0..40 {
            line.add(f64::from(n), 1e6 + 9.6 * f64::from(n));
        }
        assert!((line.drift() - 200e-6).abs() < 1e-6, "{}", line.drift());
        assert!((line.at(40.0) - (1e6 + 384.0)).abs() < 1.0, "{}", line.at(40.0));
        for n in 40..45 {
            line.add(f64::from(n), 1e6 - 4800.0 + 9.6 * f64::from(n));
            assert!((line.drift() - 200e-6).abs() < 1e-6, "{} at {n}", line.drift());
        }
        assert!((line.at(45.0) - (1e6 - 4800.0 + 432.0)).abs() < 1.0, "{}", line.at(45.0));
    }

    #[test]
    fn a_line_of_few_figures_leans_to_clocks_that_are_not_apart() {
        let mut line = Line::new(RATE);
        // a quarter of a millisecond of error on the second one
        line.add(0.0, 0.0);
        line.add(1.0, 12.0);
        assert!(line.drift() > 0.0 && line.drift() < 30e-6, "{}", line.drift());
    }
}

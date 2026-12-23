//! What the calls of one side of a bridge tell of its device's clock.
//!
//! A clock runs smoothly, its calls do not. They come a little early or late, and some devices
//! (Windows' shared ones) skip one now and then and ask for twice as much up to a fifth of a
//! second later, or bring two at once and then nothing for as long. A call late or skipped leaves
//! the count behind the clock, sometimes for most of a second; one that comes early leaves it
//! ahead, and few do. So over a second the clock is at the count seven calls in ten are at or
//! behind, however far the others stray.

/// Counts kept of a look of a second. Shorter periods bring more calls: some are left out.
const KEPT: usize = 128;
const SPACING: f64 = 1.0 / KEPT as f64;
/// The part of the calls at or behind the clock.
const BEHIND: f64 = 0.7;
/// Calls that come within this part of a period of each other come at once, and are one.
const AT_ONCE: f64 = 0.25;
/// The first calls of a device fill its own buffer, and tell nothing of its clock (s).
const SETTLING: f64 = 0.05;
/// How long the farthest its calls strayed is held (s): this at least, twice this at most.
const HELD: f64 = 60.0;
/// A device that skips a call is a period late, or 10 ms if its periods are shorter. A call later
/// than that by this much is an accident, but for a second one within this long (s).
const LATE: f64 = 1.25;
const SHORTEST_LATE: f64 = 0.01;
const AGAIN: f64 = 120.0;
/// The latest a call is waited for (s), and the longest period (s).
const LATEST: f64 = 0.05;
const LONGEST_PERIOD: f64 = 0.2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Role {
    /// Its calls bring what its clock counted: it is at the count after them.
    Writer,
    /// Its calls ask for what its clock is about to count: it is at the count before them.
    Reader,
}

/// A call, or several at once: when the last came, for how many frames, and the count before and
/// after them, in frames more than the rate makes of the time.
#[derive(Debug, Clone, Copy)]
struct Call {
    at: f64,
    frames: f64,
    before: f64,
    after: f64,
}

pub(super) struct Cadence {
    role: Role,
    /// Frames per second, as it is set.
    rate: f64,
    /// Frames of all its calls.
    count: f64,
    first: Option<f64>,
    /// The last call of the look under way, which others may yet come with.
    last: Option<Call>,
    /// Where the clock is at some of the others, in frames more than its rate makes of the time.
    clocks: [f64; KEPT],
    kept: usize,
    next: f64,
    calls: usize,
    frames: f64,
    /// The farthest from the clock the count was at one of them: behind it for a writer that has
    /// yet to give, ahead of it for a reader that has already taken.
    edge: f64,
    /// Frames of a call, on average.
    usual: f64,
    /// How far the calls stray, over the stretch of [`HELD`] under way and the one before.
    farthest: [f64; 2],
    since: f64,
    accident: Option<f64>,
}

impl Cadence {
    pub(super) fn new(role: Role, rate: f64) -> Self {
        Self {
            role,
            rate,
            count: 0.0,
            first: None,
            last: None,
            clocks: [0.0; KEPT],
            kept: 0,
            next: 0.0,
            calls: 0,
            frames: 0.0,
            edge: f64::MIN,
            usual: 0.0,
            farthest: [0.0; 2],
            since: 0.0,
            accident: None,
        }
    }

    pub(super) fn rate(&self) -> f64 {
        self.rate
    }

    /// Frames of all the calls so far.
    pub(super) fn count(&self) -> f64 {
        self.count
    }

    /// The calls looked at since the look began.
    pub(super) fn calls(&self) -> usize {
        self.calls + usize::from(self.last.is_some())
    }

    /// Frames of a call, on average.
    pub(super) fn usual(&self) -> f64 {
        self.usual
    }

    /// How far its calls leave the count from the clock (frames): a period, and what they are late
    /// or early by.
    pub(super) fn stray(&self) -> f64 {
        self.farthest[0].max(self.farthest[1])
    }

    /// Begins a look, forgetting the one under way.
    pub(super) fn look(&mut self) {
        self.last = None;
        (self.kept, self.next, self.calls, self.frames, self.edge) = (0, 0.0, 0, 0.0, f64::MIN);
    }

    /// Counts a call for `frames`, at `at` (s); it is looked at if it came after `since`.
    pub(super) fn call(&mut self, at: f64, frames: usize, since: f64) {
        let before = self.count - self.rate * at;
        self.count += frames as f64;
        let first = *self.first.get_or_insert(at);
        if at < since.max(first + SETTLING) {
            return;
        }
        let call = Call { at, frames: frames as f64, before, after: before + frames as f64 };
        let at_once = |last: &Call| at - last.at < AT_ONCE * call.frames / self.rate;
        match self.last.filter(at_once) {
            Some(last) => {
                let frames = last.frames + call.frames;
                self.last = Some(Call { before: last.before, frames, ..call });
            }
            None => {
                self.look_at_last();
                self.last = Some(call);
            }
        }
    }

    /// Looks at the last call: no other comes with it.
    fn look_at_last(&mut self) {
        let Some(call) = self.last.take() else { return };
        let (clock, edge) = match self.role {
            Role::Writer => (call.after, call.before),
            Role::Reader => (call.before, call.after),
        };
        if self.kept < KEPT && call.at >= self.next {
            self.clocks[self.kept] = clock;
            self.kept += 1;
            self.next = call.at + SPACING;
        }
        self.edge = self.edge.max(self.outward(edge));
        self.calls += 1;
        self.frames += call.frames;
    }

    /// Ends the look, of one call at least, at `now`: where the clock is, in frames more than its
    /// rate makes of the time.
    pub(super) fn close(&mut self, now: f64) -> f64 {
        self.look_at_last();
        let clocks = &mut self.clocks[..self.kept];
        let behind = (self.kept as f64 * BEHIND) as usize;
        let (_, &mut clock, _) = clocks.select_nth_unstable_by(behind, f64::total_cmp);
        self.usual = self.frames / self.calls as f64;
        let stray = self.believed(self.edge - self.outward(clock), now);
        if now - self.since > HELD {
            self.farthest = [0.0, self.farthest[0]];
            self.since = now;
        }
        self.farthest[0] = self.farthest[0].max(stray);
        clock
    }

    /// `count`, more the farther a call leaves it from the clock.
    fn outward(&self, count: f64) -> f64 {
        match self.role {
            Role::Writer => -count,
            Role::Reader => count,
        }
    }

    /// `stray` as it is to be waited for: an accident is not, the first time.
    fn believed(&mut self, stray: f64, now: f64) -> f64 {
        let accident = stray - self.usual > LATE * self.usual.max(SHORTEST_LATE * self.rate);
        let again = accident && self.accident.replace(now).is_some_and(|before| now - before < AGAIN);
        // nothing known of the device yet: what is seen is taken for how it is
        let believed = if accident && !again && self.stray() > 0.0 { self.usual } else { stray };
        believed.min(self.usual + LATEST * self.rate).min(LONGEST_PERIOD * self.rate)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f64 = 48_000.0;

    /// The calls of a second from `from`, one each 10 ms but for what `at` makes of them: the
    /// frames of the call that was due `n` calls in, and how late it is.
    fn second(cadence: &mut Cadence, from: f64, at: impl Fn(usize) -> Option<(usize, f64)>) -> f64 {
        cadence.look();
        for n in 0..100 {
            if let Some((frames, late)) = at(n) {
                cadence.call(from + n as f64 * 0.01 + late, frames, from);
            }
        }
        cadence.close(from + 1.0)
    }

    fn regular(_: usize) -> Option<(usize, f64)> {
        Some((480, 0.0))
    }

    #[test]
    fn a_clock_is_where_most_of_its_calls_are() {
        for role in [Role::Writer, Role::Reader] {
            let mut cadence = Cadence::new(role, RATE);
            let clock = second(&mut cadence, 1.0, regular);
            // a call skipped and made up for seven calls later, eight times in a second: the count
            // is behind more often than not
            let skips = second(&mut cadence, 2.0, |n| match n % 12 {
                2 if n < 96 => None,
                9 => Some((960, 0.0)),
                _ => Some((480, 0.0)),
            });
            assert!((skips - clock).abs() < 1e-6, "{role:?}: {clock} then {skips}");
            // two calls at once, the second a period early, every fifth
            let pairs = second(&mut cadence, 3.0, |n| Some((480, if n % 5 == 4 { -0.01 } else { 0.0 })));
            assert!((pairs - clock).abs() < 1e-6, "{role:?}: {clock} then {pairs}");
        }
    }

    #[test]
    fn calls_on_time_stray_by_their_period() {
        for role in [Role::Writer, Role::Reader] {
            let mut cadence = Cadence::new(role, RATE);
            second(&mut cadence, 1.0, regular);
            assert!((cadence.stray() - 480.0).abs() < 1e-6, "{role:?}: {}", cadence.stray());
            assert_eq!(cadence.usual(), 480.0);
        }
    }

    #[test]
    fn a_writer_strays_by_what_it_is_late_and_a_reader_does_not() {
        // two calls at once, the first a period late
        let late = |n: usize| Some((480, if n == 50 { 0.01 } else { 0.0 }));
        let (mut writer, mut reader) = (Cadence::new(Role::Writer, RATE), Cadence::new(Role::Reader, RATE));
        second(&mut writer, 1.0, late);
        assert!((writer.stray() - 960.0).abs() < 1e-6, "{}", writer.stray());
        second(&mut reader, 1.0, late);
        assert!((reader.stray() - 480.0).abs() < 1e-6, "{}", reader.stray());
        // twice as much asked for once a call was skipped takes no more than there is
        let mut reader = Cadence::new(Role::Reader, RATE);
        second(&mut reader, 1.0, |n| match n {
            50 => None,
            55 => Some((960, 0.0)),
            _ => Some((480, 0.0)),
        });
        assert!((reader.stray() - 480.0).abs() < 1e-6, "{}", reader.stray());
    }

    #[test]
    fn calls_in_bursts_stray_by_the_burst_from_the_first_look_on() {
        // five calls of 4 ms at once each 20 ms, as some phones do
        for role in [Role::Writer, Role::Reader] {
            let mut cadence = Cadence::new(role, RATE);
            for n in 0..500 {
                cadence.call(f64::from(n / 5) * 0.02 + f64::from(n % 5) * 0.000_1, 192, 0.1);
            }
            cadence.close(10.0);
            assert!((cadence.stray() - 960.0).abs() < 25.0, "{role:?}: {}", cadence.stray());
            assert_eq!(cadence.usual(), 960.0, "they are one call");
        }
    }

    #[test]
    fn the_first_calls_which_fill_the_devices_buffer_are_left_out() {
        let mut cadence = Cadence::new(Role::Reader, RATE);
        // what VB-Cable asks for as it starts
        for (at, frames) in [(0.0, 1056), (0.021, 960), (0.033, 960), (0.042, 480)] {
            cadence.call(at, frames, 0.0);
        }
        assert_eq!(cadence.calls(), 0);
        for n in 0..10 {
            cadence.call(0.052 + f64::from(n) * 0.01, 480, 0.0);
        }
        cadence.close(0.15);
        assert!((cadence.stray() - 480.0).abs() < 1e-6, "{}", cadence.stray());
        assert_eq!(cadence.count(), 1056.0 + 2.0 * 960.0 + 11.0 * 480.0);
    }

    #[test]
    fn how_far_they_stray_is_held_for_a_minute_then_forgotten() {
        let mut cadence = Cadence::new(Role::Writer, RATE);
        second(&mut cadence, 1.0, regular);
        second(&mut cadence, 2.0, |n| Some((480, if n == 50 { 0.01 } else { 0.0 })));
        for n in 3..=62 {
            second(&mut cadence, f64::from(n), regular);
            assert!((cadence.stray() - 960.0).abs() < 1e-6, "{n} s: {}", cadence.stray());
        }
        for n in 63..=125 {
            second(&mut cadence, f64::from(n), regular);
        }
        assert!((cadence.stray() - 480.0).abs() < 1e-6, "{}", cadence.stray());
    }

    #[test]
    fn a_call_very_late_once_is_an_accident_and_twice_is_how_the_device_is() {
        // nothing for 30 ms, then all that was due at once
        let late = |n: usize| Some((480, if (50..53).contains(&n) { (53 - n) as f64 * 0.01 } else { 0.0 }));
        let mut cadence = Cadence::new(Role::Writer, RATE);
        second(&mut cadence, 1.0, regular);
        second(&mut cadence, 2.0, late);
        assert!((cadence.stray() - 480.0).abs() < 20.0, "a period, on average: {}", cadence.stray());
        second(&mut cadence, 40.0, late);
        assert!((cadence.stray() - 1920.0).abs() < 1e-6, "{}", cadence.stray());
    }

    #[test]
    fn periods_of_a_millisecond_are_looked_at_over_the_whole_second() {
        let mut cadence = Cadence::new(Role::Writer, RATE);
        // on time for a fifth of the second, then 2 ms late: the clock is where the late ones are
        for n in 0..1000 {
            let late = if n < 200 { 0.0 } else { 0.002 };
            cadence.call(1.0 + f64::from(n) * 0.001 + late, 48, 1.0);
        }
        assert_eq!(cadence.calls(), 950, "all but those of the device's first moments");
        let clock = cadence.close(2.0);
        assert!((clock - (48.0 - RATE * 1.002)).abs() < 1e-6, "{clock}");
    }
}

//! The turns of the actions: one thread takes them in the order they are sent, from the
//! controllers, the interface, the clock and the Auto DJ alike, and performs each at once
//! unless it has to wait. One that reads or writes a file is performed off that thread, its
//! lane waiting for it (see `prisme_actions::lane`). An action waits:
//! - while its lane has a file being read;
//! - while the lane whose outcome it reads (a load, the selection) has actions not over;
//! - while an action sent before it in its gesture is not over;
//! - behind an action of its sender waiting on its lane;
//! - behind an action waiting that reads the outcome of its lane, whoever sent it.
//!
//! The rest goes on: a hot cue on one deck while the other loads, a crossfader while a folder is
//! read. Those waiting go as soon as what held them is over, in the order they were sent.

use prisme_actions::lane::Lane;
use std::collections::{HashMap, VecDeque};
use std::hash::Hash;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use tracing::error;

/// The actions one gesture drives (a control moved, a key of the interface tapped): they keep
/// their order whatever their lanes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Gesture(u64);

impl Gesture {
    pub fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        Gesture(NEXT.fetch_add(1, Ordering::Relaxed))
    }
}

impl Default for Gesture {
    fn default() -> Self {
        Gesture::new()
    }
}

/// An action as the actions' thread takes it.
pub struct Turn {
    pub lane: Lane,
    /// The lane whose actions sent before it it reads the outcome of.
    pub follows: Option<Lane>,
    pub gesture: Gesture,
    /// Who sent it: a controller's name, empty for the interface.
    pub sender: String,
    /// Done on the actions' thread as its turn comes: what it leaves to do off it, reading or
    /// writing a file, its lane waiting for it.
    pub start: Box<dyn FnOnce() -> Option<Job> + Send>,
}

pub type Job = Box<dyn FnOnce() + Send>;

/// An action sent: made into its turn as the thread takes it, after those sent before it, with
/// the lanes as they are then (a load on the first deck without one, say). None: nothing to do.
pub type Taken = Box<dyn FnOnce(&Lanes) -> Option<Turn> + Send>;

enum Work {
    Take(Taken),
    /// The file read on a lane is over.
    Freed(Lane),
    /// Everything taken before it is done or waiting: told back.
    #[cfg(test)]
    Flush(mpsc::SyncSender<()>),
}

/// The way to the actions' thread.
pub struct Turns {
    sent: Sender<Work>,
    /// Actions sent and not over, waiting ones included.
    pending: Arc<AtomicUsize>,
}

impl Turns {
    /// The actions' thread started.
    pub fn start() -> Self {
        let (sent, taken) = mpsc::channel();
        let pending = Arc::new(AtomicUsize::new(0));
        let (freed, counted) = (sent.clone(), pending.clone());
        std::thread::Builder::new()
            .name("prisme-actions".into())
            .spawn(move || run(&taken, &freed, &counted))
            .expect("cannot start the actions' thread");
        Self { sent, pending }
    }

    /// `taken` in its turn, after everything sent before it.
    pub fn send(&self, taken: Taken) {
        self.pending.fetch_add(1, Ordering::SeqCst);
        // the thread lives as long as the application
        let _ = self.sent.send(Work::Take(taken));
    }

    /// Whether every action sent is over.
    pub fn idle(&self) -> bool {
        self.pending.load(Ordering::SeqCst) == 0
    }

    /// Waits for the thread to have taken everything sent before: done, or waiting its turn.
    #[cfg(test)]
    pub fn flush(&self) {
        let (done, flushed) = mpsc::sync_channel(1);
        let _ = self.sent.send(Work::Flush(done));
        let _ = flushed.recv();
    }
}

fn run(taken: &Receiver<Work>, freed: &Sender<Work>, pending: &Arc<AtomicUsize>) {
    let mut lanes = Lanes::default();
    for work in taken {
        match work {
            Work::Take(taken) => match catch_unwind(AssertUnwindSafe(|| taken(&lanes))) {
                Ok(Some(turn)) => lanes.take(turn, freed, pending),
                Ok(None) => over(pending),
                Err(_) => {
                    error!("an action failed as it was taken");
                    over(pending);
                }
            },
            Work::Freed(lane) => {
                lanes.reading.remove(&lane);
                lanes.start_ready(freed, pending);
            }
            #[cfg(test)]
            Work::Flush(done) => drop(done.send(())),
        }
    }
}

fn over(pending: &AtomicUsize) {
    pending.fetch_sub(1, Ordering::SeqCst);
}

/// The lanes as the actions' thread holds them.
#[derive(Default)]
pub struct Lanes {
    /// The lanes a file is read on, by the gesture reading it.
    reading: HashMap<Lane, Gesture>,
    /// The actions waiting their turn, in the order they were sent.
    waiting: VecDeque<Turn>,
    /// What those waiting hold up.
    held: Held,
}

impl Lanes {
    /// Whether `lane` has a file read on it or an action waiting there: what a load sent now
    /// would wait for.
    pub fn busy(&self, lane: Lane) -> bool {
        self.reading.contains_key(&lane) || self.held.lanes.has(&lane)
    }

    fn take(&mut self, turn: Turn, freed: &Sender<Work>, pending: &Arc<AtomicUsize>) {
        if self.waits(&turn, &self.held) {
            self.held.add(&turn);
            self.waiting.push_back(turn);
        } else {
            self.start(turn, freed, pending);
        }
    }

    /// Whether `turn` waits, sent after the actions waiting that hold up `before`.
    fn waits(&self, turn: &Turn, before: &Held) -> bool {
        self.reading.contains_key(&turn.lane)
            || turn.follows.is_some_and(|lane| self.reading.contains_key(&lane) || before.lanes.has(&lane))
            || self.reading.values().any(|&gesture| gesture == turn.gesture)
            || before.gestures.has(&turn.gesture)
            || before.senders.has(&(turn.lane, turn.sender.clone()))
            || before.read.has(&turn.lane)
    }

    /// Starts the actions waiting that no longer have to, in the order they were sent.
    fn start_ready(&mut self, freed: &Sender<Work>, pending: &Arc<AtomicUsize>) {
        let waiting = std::mem::take(&mut self.waiting);
        self.held = Held::default();
        for turn in waiting {
            if self.waits(&turn, &self.held) {
                self.held.add(&turn);
                self.waiting.push_back(turn);
            } else {
                self.start(turn, freed, pending);
            }
        }
    }

    /// Starts `turn` here; what it leaves to do with a file is done off this thread, its lane
    /// waiting for it.
    fn start(&mut self, turn: Turn, freed: &Sender<Work>, pending: &Arc<AtomicUsize>) {
        let Turn { lane, gesture, start, .. } = turn;
        let left = catch_unwind(AssertUnwindSafe(start)).unwrap_or_else(|_| {
            error!("an action failed");
            None
        });
        let Some(job) = left else {
            return over(pending);
        };
        self.reading.insert(lane, gesture);
        let (frees, counted) = (freed.clone(), pending.clone());
        let started = std::thread::Builder::new().name("prisme-files".into()).spawn(move || {
            if catch_unwind(AssertUnwindSafe(job)).is_err() {
                error!("an action failed reading its files");
            }
            over(&counted);
            let _ = frees.send(Work::Freed(lane));
        });
        if let Err(e) = started {
            // the action dropped, its answer telling it was not done; those waiting go on
            error!("no thread to read the files of {lane:?}: {e}");
            over(pending);
            let _ = freed.send(Work::Freed(lane));
        }
    }
}

/// What the actions waiting hold up: their lanes, their gestures, their senders on their lanes,
/// and the lanes whose outcome they read.
#[derive(Default)]
struct Held {
    lanes: Counted<Lane>,
    gestures: Counted<Gesture>,
    senders: Counted<(Lane, String)>,
    read: Counted<Lane>,
}

impl Held {
    fn add(&mut self, turn: &Turn) {
        self.lanes.add(turn.lane);
        self.gestures.add(turn.gesture);
        self.senders.add((turn.lane, turn.sender.clone()));
        if let Some(lane) = turn.follows {
            self.read.add(lane);
        }
    }
}

/// Keys, as many times as each was added.
struct Counted<K>(HashMap<K, usize>);

impl<K> Default for Counted<K> {
    fn default() -> Self {
        Counted(HashMap::new())
    }
}

impl<K: Eq + Hash> Counted<K> {
    fn add(&mut self, key: K) {
        *self.0.entry(key).or_default() += 1;
    }

    fn has(&self, key: &K) -> bool {
        self.0.contains_key(key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;
    use std::time::Duration;

    /// The actions' thread, and what it did, in turn.
    struct Thread {
        turns: Turns,
        done: Arc<Mutex<Vec<&'static str>>>,
    }

    /// An action sent to the thread.
    struct Sent {
        name: &'static str,
        lane: Lane,
        follows: Option<Lane>,
        sender: &'static str,
        gesture: Gesture,
    }

    fn sent(name: &'static str, lane: Lane, sender: &'static str) -> Sent {
        Sent { name, lane, follows: None, sender, gesture: Gesture::new() }
    }

    impl Sent {
        fn in_gesture(self, gesture: Gesture) -> Self {
            Sent { gesture, ..self }
        }

        fn following(self, lane: Lane) -> Self {
            Sent { follows: Some(lane), ..self }
        }
    }

    impl Thread {
        fn new() -> Self {
            Self { turns: Turns::start(), done: Arc::default() }
        }

        fn send(&self, sent: Sent) {
            let done = self.done.clone();
            self.turns.send(Box::new(move |_| {
                Some(Turn {
                    lane: sent.lane,
                    follows: sent.follows,
                    gesture: sent.gesture,
                    sender: sent.sender.into(),
                    start: Box::new(move || {
                        done.lock().unwrap().push(sent.name);
                        None
                    }),
                })
            }));
        }

        /// A file read on `lane` in `gesture` until the sender it gives is sent to or dropped.
        fn reading(&self, lane: Lane, gesture: Gesture) -> mpsc::SyncSender<()> {
            let (release, wait) = mpsc::sync_channel(1);
            let done = self.done.clone();
            self.turns.send(Box::new(move |_| {
                Some(Turn {
                    lane,
                    follows: None,
                    gesture,
                    sender: "DDJ".into(),
                    start: Box::new(move || {
                        Some(Box::new(move || {
                            let _ = wait.recv_timeout(Duration::from_secs(5));
                            done.lock().unwrap().push("file");
                        }))
                    }),
                })
            }));
            release
        }

        /// What was done of what was sent so far, the rest waiting.
        fn done(&self) -> Vec<&'static str> {
            self.turns.flush();
            self.done.lock().unwrap().clone()
        }

        /// What was done once everything sent is over.
        fn settled(&self) -> Vec<&'static str> {
            for _ in 0..1000 {
                if self.turns.idle() {
                    return self.done();
                }
                std::thread::sleep(Duration::from_millis(2));
            }
            panic!("never settled");
        }
    }

    #[test]
    fn the_actions_are_done_in_the_order_they_are_sent() {
        let thread = Thread::new();
        for name in ["press", "crossfader", "release"] {
            thread.send(sent(name, Lane::Mixer, "DDJ"));
        }
        assert_eq!(thread.done(), ["press", "crossfader", "release"]);
    }

    #[test]
    fn a_file_read_holds_up_its_lane_alone() {
        let thread = Thread::new();
        let loading = thread.reading(Lane::Track(1), Gesture::new());
        thread.send(sent("play B", Lane::Track(1), ""));
        thread.send(sent("hot cue A", Lane::Track(0), ""));
        thread.send(sent("crossfader", Lane::Mixer, "Other"));
        assert_eq!(thread.done(), ["hot cue A", "crossfader"]);
        loading.send(()).unwrap();
        assert_eq!(thread.settled(), ["hot cue A", "crossfader", "file", "play B"]);
    }

    #[test]
    fn a_gesture_keeps_its_order_whatever_its_lanes() {
        let thread = Thread::new();
        let gesture = Gesture::new();
        let loading = thread.reading(Lane::Track(0), gesture);
        thread.send(sent("headphones B", Lane::Settings(1), "DDJ").in_gesture(gesture));
        thread.send(sent("crossfader", Lane::Mixer, "Other"));
        assert_eq!(thread.done(), ["crossfader"]);
        loading.send(()).unwrap();
        assert_eq!(thread.settled(), ["crossfader", "file", "headphones B"]);
    }

    #[test]
    fn a_sender_s_later_actions_on_a_lane_follow_its_one_waiting_there() {
        let thread = Thread::new();
        let gesture = Gesture::new();
        let loading = thread.reading(Lane::Track(0), gesture);
        thread.send(sent("split on", Lane::Mixer, "DDJ").in_gesture(gesture));
        thread.send(sent("split off", Lane::Mixer, "DDJ"));
        thread.send(sent("crossfader", Lane::Mixer, "Other"));
        thread.send(sent("tempo", Lane::Settings(0), "DDJ"));
        assert_eq!(thread.done(), ["crossfader", "tempo"]);
        loading.send(()).unwrap();
        assert_eq!(thread.settled(), ["crossfader", "tempo", "file", "split on", "split off"]);
    }

    #[test]
    fn an_action_reading_another_lane_s_outcome_waits_for_what_was_sent_there_before() {
        let thread = Thread::new();
        let reading = thread.reading(Lane::Library, Gesture::new());
        thread.send(sent("load A", Lane::Track(0), "CDJ").following(Lane::Library));
        thread.send(sent("next", Lane::Library, "CDJ"));
        thread.send(sent("play B", Lane::Track(1), "CDJ"));
        assert_eq!(thread.done(), ["play B"]);
        reading.send(()).unwrap();
        assert_eq!(thread.settled(), ["play B", "file", "load A", "next"]);
    }

    #[test]
    fn what_an_action_waiting_reads_is_left_as_it_is_until_it_read_it() {
        let thread = Thread::new();
        let reading = thread.reading(Lane::Library, Gesture::new());
        thread.send(sent("load A", Lane::Track(0), "CDJ").following(Lane::Library));
        thread.send(sent("row clicked", Lane::Library, ""));
        assert!(thread.done().is_empty());
        reading.send(()).unwrap();
        assert_eq!(thread.settled(), ["file", "load A", "row clicked"]);
    }

    #[test]
    fn a_lane_is_busy_while_a_file_is_read_there_or_an_action_waits_there() {
        let thread = Thread::new();
        let loading = thread.reading(Lane::Track(0), Gesture::new());
        thread.send(sent("play A", Lane::Track(0), ""));
        let busy = Arc::new(Mutex::new(Vec::new()));
        let seen = busy.clone();
        thread.turns.send(Box::new(move |lanes| {
            *seen.lock().unwrap() = [Lane::Track(0), Lane::Track(1)].map(|lane| lanes.busy(lane)).to_vec();
            None
        }));
        thread.done();
        assert_eq!(*busy.lock().unwrap(), [true, false]);
        drop(loading);
        thread.settled();
    }

    #[test]
    fn thousands_waiting_go_in_turn_at_once() {
        let thread = Thread::new();
        let gesture = Gesture::new();
        let loading = thread.reading(Lane::Track(0), gesture);
        thread.send(sent("on", Lane::Mixer, "DDJ").in_gesture(gesture));
        for at in 0..20_000 {
            thread.send(sent(if at % 2 == 0 { "off" } else { "on" }, Lane::Mixer, "DDJ"));
        }
        assert!(thread.done().is_empty());
        loading.send(()).unwrap();
        let done = thread.settled();
        assert_eq!(done.len(), 20_002);
        assert_eq!(done.last(), Some(&"on"));
    }

    #[test]
    fn an_action_that_panics_fails_alone() {
        let thread = Thread::new();
        thread.turns.send(Box::new(|_| panic!("a bug as it is taken")));
        thread.turns.send(Box::new(|_| {
            Some(Turn {
                lane: Lane::Mixer,
                follows: None,
                gesture: Gesture::new(),
                sender: String::new(),
                start: Box::new(|| Some(Box::new(|| panic!("a bug reading a file")))),
            })
        }));
        thread.turns.send(Box::new(|_| {
            Some(Turn {
                lane: Lane::Mixer,
                follows: None,
                gesture: Gesture::new(),
                sender: String::new(),
                start: Box::new(|| panic!("a bug as it starts")),
            })
        }));
        thread.send(sent("next", Lane::Mixer, ""));
        assert_eq!(thread.settled(), ["next"]);
    }
}

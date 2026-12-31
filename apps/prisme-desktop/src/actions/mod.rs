//! The actions of the application, with one way in for all who ask for them
//! ([`Actions::perform`]): the controllers from their threads, the interface
//! ([`Actions::perform_asked`]), the clock and the Auto DJ. One thread performs them in the order
//! they are sent, those reading a file off it, their lane waiting for them (see `turns`). What
//! an action changes of the library (a cue, a beat grid) is in memory and in the engine at once,
//! and kept in the library in turn by a worker of its own ([`Actions::keep`]). What each action does is in `perform`; the zones'
//! modules hold what the actions and the interface's commands both do, done once. What the
//! actions keep between presses is here, and the view of the application the controllers'
//! lights and values are read from ([`Actions::view`]). The actions the interface performs (its
//! windows, the focus of its search), a controller tells it (`ui-action`); those of the library
//! done, whoever asked, are told it to bring the library into sight, and the settings a
//! controller moves, for it to show them where its screen does not ([`DONE_EVENT`]).

pub mod browse;
mod cues;
pub mod deck;
pub mod edits;
pub mod fx;
pub mod general;
mod keys;
mod list_edits;
pub mod loads;
mod loops;
pub mod mixer;
pub mod pads;
mod perform;
pub mod quick_add;
pub mod sampler;
pub mod transport;
mod turns;

pub use loops::{end_idle_adjusts, LoopAdjust};
mod view;

use crate::audio_host::Layout;
use crate::auto_dj::{AutoDj, Takeover};
use crate::error::{AppError, AppResult};
use crate::library_service::LibraryService;
use crate::state::{lock, AppState, MirroredGuard};
use keys::{Keys, Press};
use prisme_actions::available::available;
use prisme_actions::input::{stays, Given, Input, Inputs};
use prisme_actions::lane::{follows, lane, performed_aside, takes_selection, Lane};
use prisme_actions::moves::sets;
use prisme_actions::perform::{Memory, PerformState};
use prisme_actions::position::{fx_knob, position, shared_tempo};
use prisme_actions::view::{plays, View};
use prisme_control::{DeckAction, GeneralAction, Kind, LibraryAction, Owner, SampleAction, Target, Unknown};
use prisme_engine::EngineStatus;
use prisme_library::LibraryDb;
use serde::Serialize;
use std::borrow::Cow;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::PathBuf;
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};
use tracing::{error, warn};
pub use turns::Gesture;
use turns::{Job, Lanes, Turn, Turns};

pub use view::{view_of, view_with};

/// A failure of an action a controller asked for, for the interface to word (an `AppError`).
pub const FAILED_EVENT: &str = "action-failed";
/// An action of the library done, or the key showing the library pressed (its target), whoever
/// asked: the interface brings the library into sight, or leaves it once a track is loaded. Also
/// a setting a controller moved (see `prisme_actions::moves`), an effect knob as the knob of the
/// slot it turned: the interface shows it where its screen does not.
pub const DONE_EVENT: &str = "action-done";
/// Told as done of a turn of the library's knob back while it is on the first track or list
/// already: a phone lets its library go.
pub const PAST_FIRST: &str = "library.browse.past";

/// A move of a controller: which one, when on its clock, and how many steps a turn of its jog
/// wheels sends. Its name is borrowed as it moves, owned once sent to the actions' thread.
#[derive(Debug, Clone)]
pub struct Moved<'d> {
    pub device: Cow<'d, str>,
    pub at_s: f64,
    pub jog_steps_per_turn: f64,
}

/// Who asks for an action.
#[derive(Debug, Clone)]
pub enum Source<'d> {
    /// A controller's control moved.
    Controller(Moved<'d>),
    /// The interface: a click, a drag, a key, the command palette; `confirmed`, the DJ having
    /// said yes to what the action replaces (the track of a deck that plays).
    Interface { confirmed: bool },
}

impl Source<'_> {
    /// The name of the controller asking, empty for the interface.
    fn device(&self) -> &str {
        match self {
            Source::Controller(moved) => &moved.device,
            Source::Interface { .. } => "",
        }
    }
}

/// An action asked for, as it was sent, whenever it is performed: by whom, when on the clock of
/// the one asking (a controller's own, else Prisme's), and the track of the library it takes (a
/// load, a preview): the one the interface named, else the one selected once the library's
/// actions sent before it are over.
#[derive(Debug, Clone)]
pub struct Asked<'d> {
    pub source: Source<'d>,
    pub at_s: f64,
    pub track: Option<PathBuf>,
}

impl Asked<'_> {
    /// Sent to the actions' thread: the controller's name owned.
    fn into_owned(self) -> Asked<'static> {
        let source = match self.source {
            Source::Controller(moved) => {
                Source::Controller(Moved { device: Cow::Owned(moved.device.into_owned()), ..moved })
            }
            Source::Interface { confirmed } => Source::Interface { confirmed },
        };
        Asked { source, ..self }
    }
}

/// Who hears how an action went.
pub enum Answer {
    /// The interface, of a failure ([`FAILED_EVENT`]): a controller asked, and goes on.
    Told,
    /// The one asking.
    To(Reply),
}

impl Answer {
    fn give(self, host: &impl Host, outcome: AppResult<()>) {
        match (self, outcome) {
            (Answer::To(reply), outcome) => reply.send(outcome),
            (Answer::Told, Err(e)) if host.actions().tells(&e) => host.tell(FAILED_EVENT, &e),
            (Answer::Told, _) => {}
        }
    }
}

/// How what was asked went, told the one asking once: dropped untold (the work never done), a
/// failure.
pub struct Reply<R = ()>(Option<Box<dyn FnOnce(AppResult<R>) + Send>>);

impl<R> Reply<R> {
    pub fn to(reply: impl FnOnce(AppResult<R>) + Send + 'static) -> Self {
        Reply(Some(Box::new(reply)))
    }

    pub fn send(mut self, outcome: AppResult<R>) {
        if let Some(reply) = self.0.take() {
            reply(outcome);
        }
    }
}

impl<R> Drop for Reply<R> {
    fn drop(&mut self) {
        if let Some(reply) = self.0.take() {
            reply(Err(AppError::Other("dropped before it was done".into())));
        }
    }
}

/// What the actions are performed on, and what they tell: the application, or a bench in the
/// tests. Kept by the lanes' workers for the actions they perform in turn.
pub(crate) trait Host: Clone + Send + Sync + 'static {
    fn actions(&self) -> &Actions;
    fn app_state(&self) -> &AppState;
    /// Performs `target` driven by `input` as `asked`, at once on this thread.
    fn perform_here(&self, target: &Target, input: Input, asked: Asked) -> AppResult<()>;
    /// Tells the interface `event`.
    fn tell<P: Serialize + Clone>(&self, event: &str, payload: P);
    /// The application as the actions see it now.
    fn view(&self) -> View;

    /// Performs `target` driven by `input` as `source` asks, in its turn in `gesture` (see
    /// [`Actions::perform`]): the interface hears of a failure.
    fn perform(&self, target: &Target, input: Input, source: Source, gesture: Gesture) {
        self.actions().perform(self, target, input, source, Answer::Told, gesture);
    }
}

impl Host for AppHandle {
    fn actions(&self) -> &Actions {
        self.state::<Actions>().inner()
    }

    fn app_state(&self) -> &AppState {
        self.state::<AppState>().inner()
    }

    fn perform_here(&self, target: &Target, input: Input, asked: Asked) -> AppResult<()> {
        if target.owner() != Owner::Rust {
            return Err(AppError::NotPerformed(target.to_string()));
        }
        let library = self.try_state::<Arc<LibraryService>>();
        let library = library.as_ref().map(|l| &l.db);
        let (state, actions) = (self.app_state(), self.actions());
        Performing { state, actions, app: Some(self), library, asked }.perform(target, input)
    }

    fn tell<P: Serialize + Clone>(&self, event: &str, payload: P) {
        if let Err(e) = self.emit(event, payload) {
            warn!("the interface not told {event}: {e}");
        }
    }

    fn view(&self) -> View {
        self.actions().view(self)
    }
}

/// Performs `target` driven by `input` as `asked`, here: one that panics fails as any other,
/// the thread asking (a controller's, the interface's turn) going on. One the interface brings
/// into sight, done, it is told, and a setting a controller moved ([`DONE_EVENT`]), unless it
/// could not move (see `available`).
fn perform_here<H: Host>(host: &H, target: &Target, input: Input, asked: Asked) -> AppResult<()> {
    let moved = matches!(asked.source, Source::Controller(_))
        && sets(target)
        && host.actions().tells_move(&asked.source, target, input);
    let told = told(host.app_state(), target, input);
    let outcome =
        catch_unwind(AssertUnwindSafe(|| host.perform_here(target, input, asked))).unwrap_or_else(|_| {
            error!("{target} failed");
            Err(AppError::Other(format!("{target} failed")))
        });
    if outcome.is_ok() && in_sight(target, input) {
        host.tell(DONE_EVENT, told);
    } else if outcome.is_ok() && moved && available(&host.view(), target) {
        host.tell(DONE_EVENT, moved_as(host.app_state(), target).to_string());
    }
    outcome
}

/// The deck a load without one goes to: the first in use without a track nor a load waiting
/// (`lanes`), else the first whose track is not heard, else deck A.
fn free_deck(state: &AppState, lanes: &Lanes) -> usize {
    let free = (0..state.decks_in_use()).filter(|&deck| !lanes.busy(Lane::Track(deck)));
    let (empty, held): (Vec<_>, Vec<_>) = free.partition(|&deck| !state.has_track(deck));
    let stopped = |&deck: &usize| !state.deck_status(deck).is_ok_and(|s| plays(&s));
    empty.first().copied().or_else(|| held.into_iter().find(stopped)).unwrap_or(0)
}

/// Whether the interface brings into sight what `target` did, driven by `input`: an action of
/// the library, or the key showing it, pressed or turned (not let go).
/// What the interface is told of `target` done, given `input`, as the library stands before:
/// the knob turned back from the first track or list, [`PAST_FIRST`]; else the action.
fn told(state: &AppState, target: &Target, input: Input) -> String {
    let back = match target {
        Target::Library(LibraryAction::Browse) => input.amount() < 0.0,
        Target::Library(LibraryAction::Previous | LibraryAction::PagePrevious) => input.amount() > 0.0,
        _ => false,
    };
    if back && lock(&state.library).browser.knob_at_first() {
        PAST_FIRST.to_owned()
    } else {
        target.to_string()
    }
}

fn in_sight(target: &Target, input: Input) -> bool {
    let acts = match input {
        Input::Value(value) | Input::Set(value) | Input::Stands(value) => value > 0.0,
        Input::Steps { steps, .. } => steps != 0.0,
    };
    acts && matches!(target, Target::Library(_) | Target::General(GeneralAction::Library))
}

/// `target`, a setting moved, as the interface is told it: an effect knob as the knob of the slot
/// it turned.
fn moved_as(state: &AppState, target: &Target) -> Target {
    match *target {
        Target::Deck(deck, DeckAction::FxKnob(knob)) => {
            Target::Deck(deck, fx_knob(knob, lock(&state.perform).decks[deck].fx_focus))
        }
        _ => target.clone(),
    }
}

pub struct Actions {
    /// What they keep between presses for themselves (see `prisme_actions::perform`): taken
    /// last, nothing else locked while it is held.
    memory: Mutex<Memory>,
    /// The controllers' faders picking their settings up, and their encoders' steps short of
    /// one.
    inputs: Mutex<Inputs>,
    /// The thread performing them in turn.
    turns: Turns,
    /// The queue of the worker keeping in the library what the actions changed.
    kept: Sender<Job>,
    /// What the actions are timed by when no controller's clock tells it.
    started: Instant,
    /// The interface's keys held that act while they are.
    keys: Keys,
}

impl Actions {
    /// The actions, the worker keeping their changes in the library started.
    pub fn start() -> Self {
        let (kept, jobs) = mpsc::channel::<Job>();
        std::thread::Builder::new()
            .name("prisme-keep".into())
            .spawn(move || {
                for job in jobs {
                    if catch_unwind(AssertUnwindSafe(job)).is_err() {
                        error!("a change of the library not kept");
                    }
                }
            })
            .expect("cannot start the worker keeping the actions' changes");
        Self {
            memory: Mutex::default(),
            inputs: Mutex::default(),
            turns: Turns::start(),
            kept,
            started: Instant::now(),
            keys: Keys::default(),
        }
    }

    /// Performs `target` driven by `input`, as `source` asks, in its turn among the actions sent
    /// (see `turns`), `gesture` one of those it drives; `answer` hears how it went. Stamped with
    /// the time it is sent; one taking the selection takes it as the library's actions sent
    /// before it leave it. Never called from the audio thread.
    pub(crate) fn perform<H: Host>(
        &self,
        host: &H,
        target: &Target,
        input: Input,
        source: Source,
        answer: Answer,
        gesture: Gesture,
    ) {
        self.send_asked(host, target, input, self.asked(source, None), answer, gesture);
    }

    /// Loads the track at `path` (not the selection) on `deck`, as the interface asks:
    /// `confirmed`, the DJ said yes to what it replaces.
    pub(crate) fn load_track<H: Host>(
        &self,
        host: &H,
        path: PathBuf,
        deck: usize,
        confirmed: bool,
        answer: Answer,
    ) {
        let target = Target::Library(LibraryAction::Load(deck));
        let asked = self.asked(Source::Interface { confirmed }, Some(path));
        self.send_asked(host, &target, Input::Value(1.0), asked, answer, Gesture::new());
    }

    /// Sends `target` driven by `input`, `asked` as it was sent, in its turn (see
    /// [`Actions::perform`]). Taken, it becomes what it is sent as, and takes the track selected
    /// then, unless it reads the selection the library's actions waiting before it leave. A key
    /// let go opens nothing: only presses load.
    fn send_asked<H: Host>(
        &self,
        host: &H,
        target: &Target,
        input: Input,
        asked: Asked,
        answer: Answer,
        gesture: Gesture,
    ) {
        let (host, target, mut asked) = (host.clone(), target.clone(), asked.into_owned());
        let let_go = matches!(input, Input::Value(value) if value <= 0.0);
        self.turns.send(Box::new(move |lanes| {
            let state = host.app_state();
            let sent = (!let_go).then(|| host.actions().sent_as(state, &target, lanes)).flatten();
            let target = sent.unwrap_or(target);
            let takes = !let_go && takes_selection(&target) && asked.track.is_none();
            let mut follows = follows(&target, !takes);
            let later = takes && follows.is_some_and(|lane| lanes.busy(lane));
            if takes && !later {
                // read now: the library may go on
                asked.track = browse::selected(state);
                follows = None;
            }
            Some(Turn {
                lane: lane(&target),
                follows,
                gesture,
                sender: asked.source.device().to_owned(),
                start: Box::new(move || {
                    if later {
                        asked.track = browse::selected(host.app_state());
                    }
                    let aside = !let_go && performed_aside(&target);
                    let perform = move || answer.give(&host, perform_here(&host, &target, input, asked));
                    if aside {
                        return Some(Box::new(perform) as Job);
                    }
                    perform();
                    None
                }),
            })
        }));
    }

    /// An action `source` asks for now, taking `track` of the library.
    fn asked<'d>(&self, source: Source<'d>, track: Option<PathBuf>) -> Asked<'d> {
        let at_s = match &source {
            Source::Controller(moved) => moved.at_s,
            Source::Interface { .. } => self.now_s(),
        };
        Asked { source, at_s, track }
    }

    /// What `target` is sent as, the lanes as they are (`lanes`): a load on the first deck
    /// without a track, on that deck; a smart pad on an empty slot, a load (unless its slot has
    /// a load waiting, which may fill it); the library's go, what it does now (see
    /// [`browse::go`]).
    fn sent_as(&self, state: &AppState, target: &Target, lanes: &Lanes) -> Option<Target> {
        match *target {
            Target::Library(LibraryAction::LoadFree) => {
                Some(Target::Library(LibraryAction::Load(free_deck(state, lanes))))
            }
            Target::Library(LibraryAction::Go) => browse::go(state).map(Target::Library),
            Target::Deck(deck, DeckAction::Sample(slot, SampleAction::Smart))
                if !lanes.busy(Lane::Sample(deck, slot)) && lock(&state.samplers)[deck][slot].is_none() =>
            {
                Some(Target::Deck(deck, DeckAction::Sample(slot, SampleAction::Load)))
            }
            _ => None,
        }
    }

    /// `job` done in its turn on `lane`, off the actions' thread, the lane waiting for it (the
    /// Auto DJ's load of a deck, the interface's gesture on the library, the clock's look at the
    /// library's rows).
    pub(crate) fn in_turn_on(&self, lane: Lane, job: impl FnOnce() + Send + 'static) {
        self.turns.send(Box::new(move |_| {
            Some(Turn {
                lane,
                follows: None,
                gesture: Gesture::new(),
                sender: String::new(),
                start: Box::new(move || Some(Box::new(job) as Job)),
            })
        }));
    }

    /// What the DJ's hand did on the screen as `action` would (a cue dragged along the
    /// waveform, an edge of a loop), in its turn on the track of `deck`; `reply` hears how it
    /// went. Refused as `action` under a record holding the deck in place.
    fn by_hand(
        &self,
        app: &AppHandle,
        deck: usize,
        action: DeckAction,
        reply: Reply,
        edit: impl FnOnce(&Performing) -> AppResult<()> + Send + 'static,
    ) {
        let doing = app.clone();
        self.in_turn_on(Lane::Track(deck), move || {
            let (state, actions) = (doing.app_state(), doing.actions());
            let library = doing.try_state::<Arc<LibraryService>>();
            let library = library.as_ref().map(|l| &l.db);
            let asked = actions.asked(Source::Interface { confirmed: false }, None);
            let hand = Performing { state, actions, app: Some(&doing), library, asked };
            reply.send(transport::record_allows(state, deck, action).and_then(|()| edit(&hand)));
        });
    }

    /// Keeps in the library what `write` writes, in turn after what was kept before: the
    /// change is in memory and in the engine already.
    pub(crate) fn keep(&self, write: impl FnOnce() + Send + 'static) {
        // the worker lives as long as the application
        let _ = self.kept.send(Box::new(write));
    }

    /// A tap of the tempo of `deck` at `at_s`: the tempo, to a hundredth of a BPM, once there
    /// are enough taps.
    pub(crate) fn tapped(&self, deck: usize, at_s: f64) -> Option<f64> {
        let bpm = lock(&self.memory).decks[deck].taps.tap(at_s)?;
        Some((bpm * 100.0).round() / 100.0)
    }

    /// Whether the interface is told of `failure`, of an action a controller asked for: a
    /// refusal of a deck's record once for the messages of a gesture (see `Refusals`).
    fn tells(&self, failure: &AppError) -> bool {
        match *failure {
            AppError::RecordHolds { deck } => lock(&self.memory).refusals.tells(deck, self.now_s()),
            _ => true,
        }
    }

    /// Whether the interface is told that the controller asking moved the setting `target` with
    /// `input` (see `Moves`).
    fn tells_move(&self, source: &Source, target: &Target, input: Input) -> bool {
        !self.only_stands(source, target, input)
            && lock(&self.memory).moves.tells(target, input, self.now_s())
    }

    /// Whether `input` only tells where a controller's fader or switch stands: the setting of `target` goes
    /// there if it can, and nothing else comes of it.
    fn only_stands(&self, source: &Source, target: &Target, input: Input) -> bool {
        match (source, input) {
            (Source::Controller(_), Input::Stands(_)) => true,
            (Source::Controller(by), Input::Value(_)) => {
                stays(target) && lock(&self.inputs).waits(&by.device, target)
            }
            _ => false,
        }
    }

    /// Seconds since Prisme started: the clock of the actions no controller times.
    pub(crate) fn now_s(&self) -> f64 {
        self.started.elapsed().as_secs_f64()
    }

    /// A page of the interface loaded: the keys the one before held are let go, nothing done.
    pub fn page_loaded(&self) {
        self.keys.clear();
    }

    /// The interface's keys held whose time came in `view`, performed (see `keys`): an action
    /// let go after it, its key let go meanwhile.
    pub fn fire_keys(&self, host: &impl Host, view: &View) {
        let source = || Source::Interface { confirmed: false };
        for (key, action) in self.keys.due(self.now_s(), view) {
            let gesture = Gesture::new();
            host.perform(&action, Input::Value(1.0), source(), gesture);
            if self.keys.fired(&key) {
                host.perform(&action, Input::Value(0.0), source(), gesture);
            }
        }
    }

    /// The controller `device` was opened, or drives something else: what its faders tell first is
    /// where they stand.
    pub fn controller_opened(&self, device: &str) {
        lock(&self.inputs).forget(device);
    }

    /// Whether what `target` sets has yet to go where the control of `device` driving it stands.
    pub fn waits(&self, device: &str, target: &Target) -> bool {
        lock(&self.inputs).waits(device, target)
    }

    /// Whether the control of `device` driving `target`, standing at `place`, has yet to be brought
    /// to its setting, now at `position`, to drive it.
    pub fn apart(&self, device: &str, target: &Target, place: f32, position: f32) -> bool {
        lock(&self.inputs).apart(device, target, place, position)
    }

    /// The control of `device` driving `target` in another layer moved to `value`, and drove
    /// something else: it is brought to its setting again before it drives it.
    pub fn moved_elsewhere(&self, device: &str, target: &Target, value: f32) {
        lock(&self.inputs).lose(device, target, Input::Value(value));
    }

    /// `target` is about to be put at `value`, where the control of `device` stands.
    pub fn put(&self, device: &str, target: &Target, value: f32) {
        lock(&self.inputs).put(device, target, value);
    }

    /// What a controller `device`'s `input` gives `target`, an action the interface performs: a
    /// key's value, an encoder's whole steps (those short of one kept for its next move); none
    /// for an encoder on a key.
    pub fn interface_value(&self, device: &str, target: &Target, input: Input) -> Option<f32> {
        match lock(&self.inputs).resolve(device, target, input, None, false)? {
            Given::Value(value) => Some(value),
            Given::Steps(steps) => Some(steps as f32),
        }
    }

    /// The application as the actions see it now.
    pub fn view(&self, app: &AppHandle) -> View {
        let auto_dj = app.try_state::<AutoDj>().is_some_and(|a| a.plays());
        view_of(&app.state(), auto_dj, &self.memory, self.now_s())
    }

    /// [`Actions::view`] with the engine at `status`, its device laying the decks out as
    /// `layout` says (see [`view_with`]).
    pub fn view_with(&self, app: &AppHandle, status: EngineStatus, layout: Option<Layout>) -> View {
        let auto_dj = app.try_state::<AutoDj>().is_some_and(|a| a.plays());
        view_with(&app.state(), status, layout, auto_dj, &self.memory, self.now_s())
    }

    /// Waits, `within` at most, for the actions sent to be performed, then for what they changed
    /// to be kept in the library: whether they all were.
    pub fn finish(&self, within: Duration) -> bool {
        let waiting = Instant::now();
        while !self.turns.idle() {
            if waiting.elapsed() >= within {
                return false;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        let (kept, over) = mpsc::sync_channel(1);
        self.keep(move || {
            let _ = kept.send(());
        });
        over.recv_timeout(within.saturating_sub(waiting.elapsed())).is_ok()
    }

    /// Waits for the actions waiting their turn and what they keep, as long as a test may.
    #[cfg(test)]
    pub fn settle(&self) {
        assert!(self.finish(Duration::from_secs(10)), "the actions never settled");
    }

    /// Waits for the actions sent to be done, or waiting their turn.
    #[cfg(test)]
    pub fn flush(&self) {
        self.turns.flush();
    }
}

/// An action being performed on the application's state, as it was asked.
struct Performing<'a> {
    state: &'a AppState,
    actions: &'a Actions,
    /// What the Auto DJ and the library's edits are reached by: none in a test.
    app: Option<&'a AppHandle>,
    /// Where the cues are kept, once open.
    library: Option<&'a Arc<LibraryDb>>,
    asked: Asked<'a>,
}

impl Performing<'_> {
    /// The Auto DJ, if it runs.
    fn auto_dj(&self) -> Option<tauri::State<'_, AutoDj>> {
        self.app.and_then(|app| app.try_state::<AutoDj>())
    }

    /// What the pads hold, which the interface shows.
    fn perform_state(&self) -> MirroredGuard<'_, PerformState> {
        lock(&self.state.perform)
    }

    /// What the actions keep for themselves: let go before any other lock is taken.
    fn memory(&self) -> MutexGuard<'_, Memory> {
        lock(&self.actions.memory)
    }

    /// The Auto DJ, if it runs, lets go of what the DJ takes over by hand.
    fn take_over(&self, takeover: Takeover) {
        take_over(self.auto_dj().as_deref(), takeover);
    }

    /// The track on `deck` played or paused; the Auto DJ lets the deck go.
    fn set_playing(&self, deck: usize, playing: bool) -> AppResult<()> {
        transport::set_playing(self.state, self.auto_dj().as_deref(), deck, playing)
    }

    /// To `seconds` into the track on `deck`; the Auto DJ lets the deck go.
    fn seek(&self, deck: usize, seconds: f64) -> AppResult<()> {
        transport::seek(self.state, self.auto_dj().as_deref(), deck, seconds)
    }

    /// Seconds on the clock of the one asking as the action was sent: a controller's own, else
    /// Prisme's.
    fn at_s(&self) -> f64 {
        self.asked.at_s
    }

    /// Who asks.
    fn source(&self) -> &Source<'_> {
        &self.asked.source
    }

    /// The track of the library it takes: the one selected as it was sent, or the one named.
    fn track(&self) -> Option<&std::path::Path> {
        self.asked.track.as_deref()
    }

    /// Keeps in the library, once it is open, what `write` writes there (see [`Actions::keep`]).
    fn keep(&self, what: impl FnOnce(&LibraryDb) -> Result<(), prisme_library::DbError> + Send + 'static) {
        let Some(library) = self.library.cloned() else { return };
        self.actions.keep(move || {
            if let Err(e) = what(&library) {
                error!("a change of the library not kept: {e}");
            }
        });
    }

    /// Whether the audience hears what `target` sets: a deck's own settings while it plays, the
    /// others while any does.
    fn is_heard(&self, target: &Target) -> bool {
        match target.deck() {
            Some(deck) => self.state.deck_status(deck).is_ok_and(|status| plays(&status)),
            None => self.state.is_playing(),
        }
    }

    /// What `input` gives `target`: the interface's faders set what they show, a controller's
    /// pick their setting up first (see `Inputs`), but the tempo of decks in sync, which each of
    /// their faders moves from where it stands; nothing while it gives nothing.
    fn given(&self, target: &Target, input: Input) -> Option<Given> {
        match (&self.asked.source, input) {
            (Source::Interface { .. }, Input::Value(value)) => Some(Given::Value(value)),
            // the interface's encoders under a name no controller has
            (Source::Interface { .. }, steps) => {
                let at = position(target, self);
                lock(&self.actions.inputs).resolve("", target, steps, at, false)
            }
            (Source::Controller(moved), input) => {
                let shared = shared_tempo(target, self).filter(|_| !matches!(input, Input::Set(_)));
                if let Some(at) = shared {
                    let by = lock(&self.actions.inputs).travel(&moved.device, target, input)?;
                    return Some(Given::Value(at + by));
                }
                let at = position(target, self);
                let heard = at.is_some() && self.is_heard(target);
                lock(&self.actions.inputs).resolve(&moved.device, target, input, at, heard)
            }
        }
    }
}

/// The Auto DJ, if there is one, lets go of what the DJ took over by hand.
pub fn take_over(auto_dj: Option<&AutoDj>, takeover: Takeover) {
    if let Some(auto_dj) = auto_dj {
        auto_dj.take_over(takeover);
    }
}

/// What the interface gives `target` as `value`: an encoder's steps, else a key's or a fader's
/// value.
fn interface_input(target: &Target, value: f32) -> Input {
    Input::of(value, target.kind() == Kind::Encoder, None)
}

impl Actions {
    /// Performs the action `target` driven to `value` (an encoder's steps, if it says so), as
    /// the interface asks: `confirmed`, the DJ said yes to what it replaces, the track it takes
    /// the one the DJ was asked about (`track`), else the one selected; `reply` hears how it
    /// went. The interface sends its actions one after the other, each once the one before
    /// reached Prisme: they are sent in turn in that order, a key let go after it was pressed.
    pub fn perform_asked(
        &self,
        app: &AppHandle,
        target: &str,
        value: Option<f32>,
        confirmed: bool,
        track: Option<PathBuf>,
        reply: Reply,
    ) {
        let target = match target.parse::<Target>() {
            Ok(target) => target,
            Err(e) => return reply.send(Err(AppError::Other(e.to_string()))),
        };
        let Some(value) = value else {
            return reply.send(Err(AppError::Other(format!("{target} given no value"))));
        };
        let (answer, gesture) = (Answer::To(reply), Gesture::new());
        let send = |target: &Target, input, answer| {
            let asked = self.asked(Source::Interface { confirmed }, track.clone());
            self.send_asked(app, target, input, asked, answer, gesture);
        };
        match self.keys.press(&target, value, self.now_s()) {
            Press::Act => send(&target, interface_input(&target, value), answer),
            Press::Wait => answer.give(app, Ok(())),
            Press::Tap => {
                send(&target, Input::Value(1.0), answer);
                send(&target, Input::Value(0.0), Answer::Told);
            }
            Press::Release(hold) => send(&hold, Input::Value(0.0), answer),
            Press::Held(hold) => {
                send(&hold, Input::Value(1.0), answer);
                send(&hold, Input::Value(0.0), Answer::Told);
            }
        }
    }

    /// The interface's press of the key `target` lost (the key gone from under the pointer):
    /// let go, without what its release does.
    pub fn lose_key(&self, target: &str) -> AppResult<()> {
        let target: Target = target.parse().map_err(|e: Unknown| AppError::Other(e.to_string()))?;
        self.keys.lost(&target);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_interface_gives_an_encoder_steps_and_the_others_values() {
        let input = |id: &str, value| interface_input(&id.parse().unwrap(), value);
        assert!(matches!(input("deck1.loop.move", -1.0), Input::Steps { steps, .. } if steps == -1.0));
        assert!(matches!(input("library.browse", 3.0), Input::Steps { steps, .. } if steps == 3.0));
        assert!(matches!(input("deck1.eq.low", 0.25), Input::Value(v) if v == 0.25));
        assert!(matches!(input("deck1.play", 1.0), Input::Value(v) if v == 1.0));
    }
}

#[cfg(test)]
pub(crate) mod bench {
    //! An application whose engine no sound card calls: what an action sends it is read back.

    use super::*;
    use crate::audio_host::AudioSession;
    use crate::dto::{AudioInfo, AudioSettings, Opened};
    use crate::state::LoadedTrack;
    use prisme_audio_io::Backend;
    use prisme_engine::{ChannelSet, Command, Engine, EngineConfig, OutputRouting};
    use prisme_rig::{Plan, Resolved};
    use prisme_session::JsonFile;

    /// How long a track of the tests lasts (s).
    pub const TRACK_S: f64 = 10.0;

    /// A quiet track of [`TRACK_S`] on the disk, written for the test `name` to be loaded as a
    /// DJ would, and removed with it.
    pub struct Track(pub PathBuf);

    impl Drop for Track {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }

    pub fn track(name: &str) -> Track {
        let path = std::env::temp_dir().join(format!("prisme-bench-{name}-{}.wav", std::process::id()));
        let spec = hound::WavSpec {
            channels: 2,
            sample_rate: 48_000,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let mut writer = hound::WavWriter::create(&path, spec).unwrap();
        for _ in 0..(TRACK_S * 48_000.0) as usize * 2 {
            writer.write_sample(0i16).unwrap();
        }
        writer.finalize().unwrap();
        Track(path)
    }

    pub struct Bench {
        pub state: AppState,
        pub actions: Actions,
        pub library: Arc<LibraryDb>,
        engine: Mutex<Engine>,
        /// What the interface was told, in turn.
        told: Mutex<Vec<(String, serde_json::Value)>>,
    }

    impl Bench {
        /// Two decks mixed by Prisme, the audio running on an ASIO card with the turntables on
        /// it.
        pub fn new() -> Self {
            let config = EngineConfig::new(48_000, 2, &prisme_timecode::SERATO_CV02_A);
            let (engine, controller) = prisme_engine::create(config);
            let info = AudioInfo {
                backend: Backend::Asio,
                device: String::new(),
                sample_rate: 48_000,
                decks: 2,
                simulated: false,
                missing: None,
            };
            let card = || Opened { backend: Backend::Asio, device: Some("Card".into()), buffer_frames: None };
            let card = AudioSettings { outputs: vec![card()], inputs: vec![card()], simulate: false };
            let state = AppState::new(JsonFile::in_memory(Default::default()));
            let mut session = AudioSession::idle(controller, config, info);
            session.settings = card;
            session.resolved = Resolved {
                routing: OutputRouting::software(ChannelSet::pair(0), ChannelSet::pair(2), ChannelSet::NONE),
                deck_inputs: [Some(0), Some(2), None, None].map(ChannelSet::pairs),
                ..Plan::default().resolve(&[], &[])
            };
            *lock(&state.session) = Some(session);
            let library = Arc::new(LibraryDb::open_in_memory().unwrap());
            Self {
                state,
                actions: Actions::start(),
                library,
                engine: Mutex::new(engine),
                told: Mutex::default(),
            }
        }

        /// Four decks on the two turntables: C reads A's, D reads B's.
        pub fn layer_four_decks(&self) {
            let mut session = lock(&self.state.session);
            let session = session.as_mut().unwrap();
            session.info.decks = 4;
            session.resolved.deck_inputs = [0, 2, 0, 2].map(ChannelSet::pair);
        }

        /// The decks heard as `routing` says on the running audio.
        pub fn route(&self, routing: OutputRouting) {
            lock(&self.state.session).as_mut().unwrap().resolved.routing = routing;
        }

        /// `path` selected in the library, listed alone.
        pub fn select(&self, path: &std::path::Path) {
            let path = path.display().to_string();
            self.state.browse(|l| {
                let rows = l.browser.entries([(path.clone(), None)]);
                l.browser.show(prisme_library::browse::List::Prepare, rows);
                let entry = l.browser.find(&path, None).expect("listed");
                l.browser.select(entry, prisme_library::browse::Pick::Only);
            });
        }

        /// Nothing selected in the library.
        pub fn unselect(&self) {
            self.state.browse(|l| l.browser.put_cursor(None));
        }

        /// What the interface was told since last asked: each event and what it carried.
        pub fn told(&self) -> Vec<(String, serde_json::Value)> {
            std::mem::take(&mut *lock(&self.told))
        }

        /// The application as the actions see it now.
        pub fn view(&self) -> View {
            view_of(&self.state, false, &self.actions.memory, 0.0)
        }

        /// `id` driven to `value` by the controller `device`.
        pub fn moved(&self, device: &str, id: &str, input: Input) -> AppResult<()> {
            let source =
                Source::Controller(Moved { device: device.into(), at_s: 0.0, jog_steps_per_turn: 720.0 });
            self.perform(id, input, source)
        }

        /// `id` driven to `value` by the controller `DDJ`.
        pub fn press(&self, id: &str, value: f32) -> AppResult<()> {
            self.moved("DDJ", id, Input::Value(value))
        }

        pub fn perform(&self, id: &str, input: Input, source: Source) -> AppResult<()> {
            self.perform_taking(id, input, source, None)
        }

        /// `id` driven by `input` as `source` asks, taking `track` of the library if it names
        /// one, else the one selected.
        pub fn perform_taking(
            &self,
            id: &str,
            input: Input,
            source: Source,
            track: Option<PathBuf>,
        ) -> AppResult<()> {
            let target: Target = id.parse().unwrap();
            assert_eq!(target.owner(), Owner::Rust, "{id}");
            let target = self.actions.sent_as(&self.state, &target, &Lanes::default()).unwrap_or(target);
            let selected = || takes_selection(&target).then(|| browse::selected(&self.state)).flatten();
            let track = track.or_else(selected);
            self.asked(self.actions.asked(source, track)).perform(&target, input)
        }

        /// An action taking no track of the library asked for by `source`, now.
        pub(in crate::actions) fn performing<'a>(&'a self, source: Source<'a>) -> Performing<'a> {
            let at_s = match &source {
                Source::Controller(moved) => moved.at_s,
                Source::Interface { .. } => self.actions.now_s(),
            };
            self.asked(Asked { source, at_s, track: None })
        }

        fn asked<'a>(&'a self, asked: Asked<'a>) -> Performing<'a> {
            Performing {
                state: &self.state,
                actions: &self.actions,
                app: None,
                library: Some(&self.library),
                asked,
            }
        }

        /// Where the fader of `id` stands.
        pub fn position(&self, id: &str) -> Option<f32> {
            position(&id.parse().unwrap(), &self.view())
        }

        /// The commands the engine was sent since last asked, not applied.
        pub fn sent(&self) -> Vec<Command> {
            lock(&self.engine).take_commands()
        }

        /// The engine run for `seconds`, a period of 10 ms at least: what it was sent applied,
        /// its state told.
        pub fn run(&self, seconds: f64) {
            let frames = 480;
            let (input, mut output) = (vec![0.0; frames * 2], vec![0.0; frames * 2]);
            let mut engine = lock(&self.engine);
            for _ in 0..(seconds / 0.01).round().max(1.0) as usize {
                engine.process(&input, 2, &mut output, 2);
            }
        }

        /// A silent track of `seconds` on `deck`, with a beat grid at `bpm` from its start if
        /// it has one, stopped at its start.
        pub fn load(&self, deck: usize, seconds: f64, bpm: Option<f64>) {
            let track = LoadedTrack::silent(&format!("deck{deck}.flac"), seconds, bpm);
            let commands = track.load_commands(deck, false);
            self.state.put_track(&self.state.ask_load(deck), Some(track), commands).unwrap();
            self.run(0.01);
        }

        /// The track on `deck` put at `seconds` on the screen, the engine run.
        pub fn at(&self, deck: usize, seconds: f64) {
            let duration_s = self.status(deck).duration_s;
            let input = Input::Value((seconds / duration_s) as f32);
            self.perform(
                &format!("deck{}.position", deck + 1),
                input,
                Source::Interface { confirmed: false },
            )
            .unwrap();
            self.run(0.01);
        }

        /// What the engine shows of `deck`.
        pub fn status(&self, deck: usize) -> prisme_engine::DeckStatus {
            self.state.deck_status(deck).unwrap()
        }
    }

    /// The bench reached as the application is: what the controllers drive performed in turn
    /// on the lanes, the interface's events kept.
    impl Host for Arc<Bench> {
        fn actions(&self) -> &Actions {
            &self.actions
        }

        fn app_state(&self) -> &AppState {
            &self.state
        }

        fn perform_here(&self, target: &Target, input: Input, asked: Asked) -> AppResult<()> {
            if target.owner() != Owner::Rust {
                return Err(AppError::NotPerformed(target.to_string()));
            }
            self.asked(asked).perform(target, input)
        }

        fn tell<P: Serialize + Clone>(&self, event: &str, payload: P) {
            lock(&self.told).push((event.to_owned(), serde_json::to_value(payload).unwrap()));
        }

        fn view(&self) -> View {
            Bench::view(self)
        }
    }
}

#[cfg(test)]
mod lanes {
    //! The actions in their turns, as the application's are.

    use super::bench::{track, Bench};
    use super::*;
    use prisme_library::CueSlot;
    use std::path::Path;
    use std::sync::mpsc::{self, SyncSender};
    use std::time::Duration;

    fn ddj() -> Source<'static> {
        Source::Controller(Moved { device: "DDJ".into(), at_s: 0.0, jog_steps_per_turn: 720.0 })
    }

    /// `id` driven to `value` by the DDJ in `gesture`.
    fn sent(bench: &Arc<Bench>, id: &str, value: f32, gesture: Gesture) {
        let target: Target = id.parse().unwrap();
        bench.actions.perform(bench, &target, Input::Value(value), ddj(), Answer::Told, gesture);
    }

    fn pressed(bench: &Arc<Bench>, id: &str) {
        let gesture = Gesture::new();
        for value in [1.0, 0.0] {
            sent(bench, id, value, gesture);
        }
    }

    /// A file read on `lane` until the sender it gives is dropped or sent to.
    fn held(bench: &Bench, lane: Lane) -> SyncSender<()> {
        let (release, wait) = mpsc::sync_channel(1);
        bench.actions.in_turn_on(lane, move || {
            let _ = wait.recv_timeout(Duration::from_secs(5));
        });
        release
    }

    #[test]
    fn the_actions_of_one_gesture_keep_their_order_whatever_their_lanes() {
        let bench = Arc::new(Bench::new());
        bench.state.update_preferences(|p| p.dj.cue_on_load = true);
        let file = track("in-turn");
        bench.select(&file.0);
        // a load heard alone in the headphones, then the deck beside it heard too
        let gesture = Gesture::new();
        sent(&bench, "library.load1", 1.0, gesture);
        sent(&bench, "deck2.headphones.on", 1.0, gesture);
        bench.actions.settle();
        assert!(lock(&bench.state.tracks)[0].is_some(), "loaded");
        assert_eq!(lock(&bench.state.decks).map(|d| d.cue)[..2], [true, true]);
    }

    fn split(bench: &Bench) -> bool {
        bench.state.preferences.read(|p| p.mixer.split_cue)
    }

    #[test]
    fn a_gesture_waiting_for_a_load_holds_up_no_other_controller() {
        let bench = Arc::new(Bench::new());
        let file = track("aside");
        bench.select(&file.0);
        let loading = held(&bench, Lane::Track(0));
        // a load, then the headphones split, on one key
        let gesture = Gesture::new();
        sent(&bench, "library.load1", 1.0, gesture);
        sent(&bench, "mixer.headphones.split.on", 1.0, gesture);
        let other = |value: f32| {
            let source =
                Source::Controller(Moved { device: "Other".into(), at_s: 0.0, jog_steps_per_turn: 720.0 });
            let crossfader: Target = "mixer.crossfader".parse().unwrap();
            bench.actions.perform(
                &bench,
                &crossfader,
                Input::Value(value),
                source,
                Answer::Told,
                Gesture::new(),
            );
        };
        other(0.5);
        other(0.75);
        bench.actions.flush();
        assert_eq!(*lock(&bench.state.crossfader), 0.5, "another controller's crossfader at once");
        assert!(!split(&bench), "the split after the load");
        loading.send(()).unwrap();
        bench.actions.settle();
        assert!(lock(&bench.state.tracks)[0].is_some() && split(&bench));
    }

    #[test]
    fn a_controller_s_later_actions_on_a_lane_follow_its_one_waiting_there() {
        let bench = Arc::new(Bench::new());
        let file = track("after-aside");
        bench.select(&file.0);
        let loading = held(&bench, Lane::Track(0));
        let gesture = Gesture::new();
        sent(&bench, "library.load1", 1.0, gesture);
        sent(&bench, "mixer.headphones.split.on", 1.0, gesture);
        sent(&bench, "mixer.headphones.split.off", 1.0, Gesture::new());
        bench.actions.flush();
        assert!(!split(&bench));
        loading.send(()).unwrap();
        bench.actions.settle();
        assert!(!split(&bench), "turned on, then off");
    }

    #[test]
    fn quitting_waits_a_while_for_the_actions_waiting_and_what_they_keep() {
        let bench = Arc::new(Bench::new());
        let busy = held(&bench, Lane::Recording);
        assert!(!bench.actions.finish(Duration::from_millis(20)), "a lane busy");
        let (release, wait) = mpsc::sync_channel::<()>(1);
        bench.actions.keep(move || {
            let _ = wait.recv_timeout(Duration::from_secs(5));
        });
        busy.send(()).unwrap();
        assert!(!bench.actions.finish(Duration::from_millis(50)), "a write going on");
        release.send(()).unwrap();
        assert!(bench.actions.finish(Duration::from_secs(5)));
    }

    /// The bench, its actions failing by a bug.
    #[derive(Clone)]
    struct Panics(Arc<Bench>);

    impl Host for Panics {
        fn actions(&self) -> &Actions {
            &self.0.actions
        }

        fn app_state(&self) -> &AppState {
            &self.0.state
        }

        fn perform_here(&self, target: &Target, _: Input, _: Asked) -> AppResult<()> {
            panic!("{target} has a bug")
        }

        fn tell<P: Serialize + Clone>(&self, event: &str, payload: P) {
            self.0.tell(event, payload);
        }

        fn view(&self) -> View {
            self.0.view()
        }
    }

    #[test]
    fn an_action_that_panics_fails_alone_here_or_reading_its_files() {
        let bench = Arc::new(Bench::new());
        let panics = Panics(bench.clone());
        let perform = |id: &str| {
            let (answer, outcome) = mpsc::sync_channel(1);
            let target: Target = id.parse().unwrap();
            let reply = Reply::to(move |outcome| drop(answer.send(outcome)));
            let screen = Source::Interface { confirmed: false };
            bench.actions.perform(
                &panics,
                &target,
                Input::Value(1.0),
                screen,
                Answer::To(reply),
                Gesture::new(),
            );
            outcome
        };
        assert!(perform("deck1.play").recv().unwrap().is_err(), "here");
        let busy = held(&bench, Lane::Track(0));
        let waiting = perform("deck1.play");
        busy.send(()).unwrap();
        assert!(waiting.recv().unwrap().is_err(), "after its lane's file");
        bench.actions.settle();
        pressed(&bench, "mixer.headphones.split.on");
        bench.actions.settle();
        assert!(split(&bench), "the next goes on");
    }

    #[test]
    fn the_screen_plays_a_deck_while_the_library_reads_a_folder_and_loads_after_it() {
        let bench = Arc::new(Bench::new());
        bench.load(1, 60.0, None);
        let file = track("after-folder");
        let reading = held(&bench, Lane::Library);
        let screen = |id: &str| {
            let target: Target = id.parse().unwrap();
            let source = Source::Interface { confirmed: false };
            bench.actions.perform(&bench, &target, Input::Value(1.0), source, Answer::Told, Gesture::new());
        };
        screen("library.load1");
        screen("deck2.play");
        bench.actions.flush();
        bench.run(0.05);
        assert!(bench.status(1).playing, "not held up by the folder");
        bench.select(&file.0);
        reading.send(()).unwrap();
        bench.actions.settle();
        let loaded = lock(&bench.state.tracks)[0].as_ref().map(|t| t.path.clone());
        assert_eq!(loaded, Some(file.0.clone()), "the row picked in the folder read");
    }

    #[test]
    fn a_hot_cue_is_set_at_once_while_another_deck_loads() {
        let bench = Arc::new(Bench::new());
        bench.load(0, 60.0, None);
        let file = track("loading");
        bench.select(&file.0);
        let loading = held(&bench, Lane::Track(1));
        sent(&bench, "library.load2", 1.0, Gesture::new());
        pressed(&bench, "deck1.hotcue1");
        bench.actions.flush();
        assert!(bench.state.with_track(0, |t| t.cue(CueSlot::Hot(0)).is_some()).unwrap(), "not delayed");
        assert!(lock(&bench.state.tracks)[1].is_none(), "deck B still loads");
        loading.send(()).unwrap();
        bench.actions.settle();
        assert!(lock(&bench.state.tracks)[1].is_some());
    }

    #[test]
    fn an_action_on_a_deck_that_loads_waits_for_its_track() {
        let bench = Arc::new(Bench::new());
        let file = track("then-play");
        bench.select(&file.0);
        let loading = held(&bench, Lane::Track(0));
        sent(&bench, "library.load1", 1.0, Gesture::new());
        pressed(&bench, "deck1.play");
        bench.actions.flush();
        bench.run(0.01);
        assert!(!bench.status(0).playing, "waits");
        loading.send(()).unwrap();
        bench.actions.settle();
        bench.run(0.05);
        assert!(bench.status(0).playing, "the track loaded plays");
    }

    #[test]
    fn cue_then_play_play_while_the_library_is_busy() {
        let bench = Arc::new(Bench::new());
        bench.load(0, 60.0, None);
        bench.at(0, 5.0);
        let (release, wait) = mpsc::sync_channel::<()>(1);
        bench.actions.keep(move || {
            let _ = wait.recv_timeout(Duration::from_secs(5));
        });
        sent(&bench, "deck1.cue", 1.0, Gesture::new());
        pressed(&bench, "deck1.play");
        sent(&bench, "deck1.cue", 0.0, Gesture::new());
        bench.actions.flush();
        bench.run(0.05);
        assert!(bench.status(0).playing);
        let cue_s = bench.state.with_track(0, |t| t.cue(CueSlot::Main).map(|c| c.position_s)).unwrap();
        assert!(cue_s.is_some_and(|s| (s - 5.0).abs() < 1e-3), "set at once: {cue_s:?}");
        assert!(bench.library.cues(Path::new("deck0.flac")).unwrap().is_empty(), "not kept yet");
        release.send(()).unwrap();
        bench.actions.settle();
        assert_eq!(bench.library.cues(Path::new("deck0.flac")).unwrap().len(), 1, "kept");
    }

    #[test]
    fn a_tap_is_timed_as_it_is_sent_not_as_it_is_performed() {
        let bench = Arc::new(Bench::new());
        bench.load(0, 60.0, Some(100.0));
        let busy = held(&bench, Lane::Track(0));
        let tap = |at_s: f64| {
            let source = Source::Controller(Moved { device: "DDJ".into(), at_s, jog_steps_per_turn: 720.0 });
            let tap: Target = "deck1.tap".parse().unwrap();
            bench.actions.perform(&bench, &tap, Input::Value(1.0), source, Answer::Told, Gesture::new());
        };
        for at_s in [0.0, 0.5, 1.0, 1.5] {
            tap(at_s);
        }
        busy.send(()).unwrap();
        bench.actions.settle();
        let mut taps = lock(&bench.actions.memory).decks[0].taps.clone();
        assert_eq!(taps.tap(2.0).map(|bpm| bpm.round()), Some(120.0), "taps half a second apart");
    }

    #[test]
    fn an_interface_action_dropped_before_it_is_done_tells_it_failed() {
        let (answer, outcome) = mpsc::sync_channel(1);
        drop(Reply::to(move |outcome: AppResult<()>| drop(answer.send(outcome))));
        assert!(outcome.recv().unwrap().is_err());
    }
}

#[cfg(test)]
mod selection {
    //! The loads of a controller, browsing in the library.

    use super::bench::{track, Bench, Track};
    use super::*;
    use std::sync::mpsc::{self, SyncSender};
    use std::time::Duration;

    fn pressed(bench: &Arc<Bench>, id: &str) {
        moved(bench, id, Gesture::new());
    }

    fn loaded(bench: &Bench, deck: usize) -> Option<PathBuf> {
        lock(&bench.state.tracks)[deck].as_ref().map(|t| t.path.clone())
    }

    fn selected(bench: &Bench) -> Option<PathBuf> {
        browse::selected(&bench.state)
    }

    /// `id` pressed by the CDJ in `gesture`.
    fn moved(bench: &Arc<Bench>, id: &str, gesture: Gesture) {
        let source = Source::Controller(Moved { device: "CDJ".into(), at_s: 0.0, jog_steps_per_turn: 720.0 });
        let target: Target = id.parse().unwrap();
        bench.actions.perform(bench, &target, Input::Value(1.0), source, Answer::Told, gesture);
    }

    /// A file read on `lane` until the sender it gives is dropped or sent to.
    fn held(bench: &Bench, lane: Lane) -> SyncSender<()> {
        let (release, wait) = mpsc::sync_channel(1);
        bench.actions.in_turn_on(lane, move || {
            let _ = wait.recv_timeout(Duration::from_secs(5));
        });
        release
    }

    #[test]
    fn a_load_waiting_its_turn_takes_the_track_selected_as_it_was_sent() {
        let bench = Arc::new(Bench::new());
        let files = [track("sent"), track("browsed-after")];
        listed(&bench, &files);
        pressed(&bench, "library.next");
        let loading = held(&bench, Lane::Track(0));
        pressed(&bench, "library.load1");
        pressed(&bench, "library.next");
        bench.actions.flush();
        assert_eq!(selected(&bench), Some(files[1].0.clone()), "browsed on meanwhile");
        loading.send(()).unwrap();
        bench.actions.settle();
        assert_eq!(loaded(&bench, 0), Some(files[0].0.clone()));
    }

    #[test]
    fn a_controller_browses_then_loads_without_the_interface() {
        let bench = Arc::new(Bench::new());
        let files = [track("browse-a"), track("browse-b")];
        listed(&bench, &files);
        pressed(&bench, "library.next");
        pressed(&bench, "library.next");
        pressed(&bench, "library.load2");
        bench.actions.settle();
        assert_eq!(loaded(&bench, 1), Some(files[1].0.clone()), "the second row");
        let done = ["library.next", "library.next", "library.load2"].map(|id| (DONE_EVENT.into(), id.into()));
        assert_eq!(bench.told(), done, "the interface told only what was done, to bring it into sight");
    }

    #[test]
    fn a_turn_back_from_the_first_track_is_told_as_past_it() {
        let bench = Arc::new(Bench::new());
        listed(&bench, &[track("past-a"), track("past-b")]);
        let ddj = || Source::Controller(Moved { device: "DDJ".into(), at_s: 0.0, jog_steps_per_turn: 720.0 });
        let target: Target = "library.browse".parse().unwrap();
        for steps in [1.0, 1.0, -1.0, -1.0, -1.0, 1.0] {
            let turned = Input::Steps { steps, step: None };
            bench.actions.perform(&bench, &target, turned, ddj(), Answer::Told, Gesture::new());
            bench.actions.settle();
        }
        let told: Vec<_> = bench.told().into_iter().map(|(_, target)| target).collect();
        let (on, past) = ("library.browse", PAST_FIRST);
        assert_eq!(told, [on, on, on, past, past, on]);
    }

    #[test]
    fn the_interface_is_told_of_the_library_s_actions_done_whoever_asked() {
        let bench = Arc::new(Bench::new());
        bench.load(0, 60.0, None);
        bench.press("deck1.play", 1.0).unwrap();
        bench.run(0.05);
        let file = track("told");
        listed(&bench, std::slice::from_ref(&file));
        let done = |id: &str, input: Input, source: Source| {
            let target: Target = id.parse().unwrap();
            bench.actions.perform(&bench, &target, input, source, Answer::Told, Gesture::new());
            bench.actions.settle();
            bench
                .told()
                .into_iter()
                .filter(|(event, _)| event == DONE_EVENT)
                .map(|(_, target)| target)
                .collect::<Vec<_>>()
        };
        let ddj = || Source::Controller(Moved { device: "DDJ".into(), at_s: 0.0, jog_steps_per_turn: 720.0 });
        let screen = || Source::Interface { confirmed: false };
        let turned = Input::Steps { steps: -1.0, step: None };
        assert_eq!(done("library.browse", turned, ddj()), ["library.browse"]);
        assert_eq!(done("library.next", Input::Value(1.0), screen()), ["library.next"], "a key, the palette");
        assert!(done("library.next", Input::Value(0.0), ddj()).is_empty(), "let go: nothing done");
        assert_eq!(done("general.library", Input::Value(1.0), ddj()), ["general.library"]);
        assert!(done("general.tempoRange", Input::Value(1.0), ddj()).is_empty(), "not the library's");
        assert_eq!(done("library.go", Input::Value(1.0), ddj()), ["library.load2"], "as it was sent");
        assert!(done("library.load1", Input::Value(1.0), ddj()).is_empty(), "refused: deck A plays");
    }

    #[test]
    fn the_interface_is_told_of_the_settings_a_controller_moves_once_while_they_move() {
        let bench = Arc::new(Bench::new());
        let done = |id: &str, input: Input, source: Source| {
            let target: Target = id.parse().unwrap();
            bench.actions.perform(&bench, &target, input, source, Answer::Told, Gesture::new());
            bench.actions.settle();
            bench.told().into_iter().filter(|(event, _)| event == DONE_EVENT).count()
        };
        let ddj = || Source::Controller(Moved { device: "DDJ".into(), at_s: 0.0, jog_steps_per_turn: 720.0 });
        let screen = || Source::Interface { confirmed: false };
        assert_eq!(done("deck1.eq.low", Input::Value(0.2), screen()), 0, "touched: in sight where it is");
        assert_eq!(done("deck1.eq.low", Input::Value(0.25), ddj()), 0, "where the knob stands");
        assert_eq!(done("deck1.eq.low", Input::Value(0.3), ddj()), 1);
        assert_eq!(done("deck1.eq.low", Input::Value(0.4), ddj()), 0, "told while it moves");
        assert_eq!(done("deck1.filter.toggle", Input::Value(1.0), ddj()), 1, "another setting at once");
        assert_eq!(done("deck1.filter.toggle", Input::Value(0.0), ddj()), 0, "let go");
        assert_eq!(done("deck1.vocals", Input::Value(1.0), ddj()), 0, "no stems: it could not move");
        assert_eq!(done("deck1.play", Input::Value(1.0), ddj()), 0, "not a setting");
        std::thread::sleep(Duration::from_millis(260));
        assert_eq!(done("deck1.eq.low", Input::Value(0.5), ddj()), 1, "moved a while");
    }

    #[test]
    fn an_effect_knob_is_told_as_the_knob_of_the_slot_it_turns() {
        let bench = Arc::new(Bench::new());
        let moved = |id: &str, value: f32| {
            let target: Target = id.parse().unwrap();
            let ddj =
                Source::Controller(Moved { device: "DDJ".into(), at_s: 0.0, jog_steps_per_turn: 720.0 });
            let input = Input::Value(value);
            bench.actions.perform(&bench, &target, input, ddj, Answer::Told, Gesture::new());
            bench.actions.settle();
            bench.told().into_iter().map(|(_, target)| target).collect::<Vec<_>>()
        };
        assert!(moved("deck1.fx.knob2", 0.5).is_empty(), "where the knob stands");
        assert_eq!(
            moved("deck1.fx.knob2", 0.6),
            ["deck1.fx2.amount"],
            "no slot focused: a slot's amount each"
        );
        assert!(moved("deck1.fx3.focus", 1.0).is_empty(), "not a setting");
        std::thread::sleep(Duration::from_millis(260));
        assert_eq!(moved("deck1.fx.knob2", 0.7), ["deck1.fx3.param2"], "the focused slot's second knob");
    }

    /// Two tracks listed in the library, nothing picked.
    fn listed(bench: &Bench, files: &[Track]) {
        bench.state.browse(|l| {
            let rows = l.browser.entries(files.iter().map(|f| (f.0.display().to_string(), None)));
            l.browser.show(prisme_library::browse::List::Prepare, rows);
        });
    }

    #[test]
    fn a_load_takes_the_row_the_library_s_actions_sent_before_it_leave() {
        let bench = Arc::new(Bench::new());
        let files = [track("left-a"), track("left-b")];
        listed(&bench, &files);
        let busy = held(&bench, Lane::Library);
        // a CDJ's track search loading what it finds, then another gesture's load
        let gesture = Gesture::new();
        for id in ["library.next", "library.load1"] {
            moved(&bench, id, gesture);
        }
        moved(&bench, "library.next", Gesture::new());
        moved(&bench, "library.load2", Gesture::new());
        busy.send(()).unwrap();
        bench.actions.settle();
        assert_eq!(loaded(&bench, 0), Some(files[0].0.clone()), "the first row, browsed to");
        assert_eq!(loaded(&bench, 1), Some(files[1].0.clone()), "the second, browsed to after");
    }

    #[test]
    fn the_clock_s_looks_at_the_rows_hold_no_library_action() {
        let bench = Arc::new(Bench::new());
        let files = [track("looked-a"), track("looked-b")];
        listed(&bench, &files);
        let looking = held(&bench, Lane::Rows);
        pressed(&bench, "library.next");
        pressed(&bench, "library.next");
        pressed(&bench, "library.load1");
        bench.actions.flush();
        assert_eq!(selected(&bench), Some(files[1].0.clone()), "browsed at once");
        looking.send(()).unwrap();
        bench.actions.settle();
        assert_eq!(loaded(&bench, 0), Some(files[1].0.clone()));
    }

    #[test]
    fn a_double_copies_the_track_the_deck_beside_was_loading() {
        let bench = Arc::new(Bench::new());
        let file = track("doubled");
        bench.select(&file.0);
        let loading = held(&bench, Lane::Track(0));
        pressed(&bench, "library.load1");
        pressed(&bench, "library.double2");
        loading.send(()).unwrap();
        bench.actions.settle();
        assert_eq!(loaded(&bench, 1), Some(file.0.clone()));
    }

    #[test]
    fn go_loads_the_track_selected_on_the_first_deck_not_heard() {
        let bench = Arc::new(Bench::new());
        let file = track("go");
        bench.load(0, 60.0, None);
        bench.press("deck1.play", 1.0).unwrap();
        bench.run(0.05);
        bench.select(&file.0);
        pressed(&bench, "library.go");
        bench.actions.settle();
        assert_eq!(loaded(&bench, 1), Some(file.0.clone()));
        bench.state.browse(|l| l.browser.set_focus(prisme_library::browse::Focus::Lists));
        assert_eq!(
            bench.actions.sent_as(&bench.state, &"library.go".parse().unwrap(), &Lanes::default()),
            Some("library.list.open".parse().unwrap())
        );
    }

    #[test]
    fn a_load_key_let_go_holds_no_deck_up() {
        let bench = Arc::new(Bench::new());
        let files = [track("first-free"), track("second-free")];
        listed(&bench, &files);
        pressed(&bench, "library.next");
        let reading = held(&bench, Lane::Library);
        for (id, value) in [("library.load", 1.0), ("library.load", 0.0), ("library.next", 1.0)] {
            let source =
                Source::Controller(Moved { device: "CDJ".into(), at_s: 0.0, jog_steps_per_turn: 720.0 });
            let target: Target = id.parse().unwrap();
            bench.actions.perform(&bench, &target, Input::Value(value), source, Answer::Told, Gesture::new());
        }
        pressed(&bench, "library.load");
        reading.send(()).unwrap();
        bench.actions.settle();
        assert_eq!(loaded(&bench, 0), Some(files[0].0.clone()));
        assert_eq!(loaded(&bench, 1), Some(files[1].0.clone()), "the second on the deck left free");
    }

    #[test]
    fn a_load_on_the_first_free_deck_skips_one_a_load_waits_for() {
        let bench = Arc::new(Bench::new());
        let file = track("free");
        bench.select(&file.0);
        let loading = held(&bench, Lane::Track(0));
        pressed(&bench, "library.load");
        loading.send(()).unwrap();
        bench.actions.settle();
        assert_eq!(loaded(&bench, 1), Some(file.0.clone()), "deck A had a load waiting");
    }

    #[test]
    fn a_load_on_the_first_stopped_deck_skips_one_a_load_waits_for() {
        let bench = Arc::new(Bench::new());
        let file = track("stopped");
        bench.load(0, 60.0, None);
        bench.load(1, 60.0, None);
        bench.select(&file.0);
        let loading = held(&bench, Lane::Track(0));
        pressed(&bench, "library.load");
        loading.send(()).unwrap();
        bench.actions.settle();
        assert_eq!(loaded(&bench, 1), Some(file.0.clone()), "deck A had a load waiting");
    }
}

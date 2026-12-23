//! The Auto DJ: plays the prepare list one track after the other, each mixed into the next
//! with the software mixer's crossfader, on decks A and B. It runs here rather than in the
//! page so that its timing holds while the window is hidden or the phone's screen is off.
//!
//! * `plan`: where a mix starts, where the next track starts, at what speed, for how long;
//! * `machine`: what to do next, from what the decks do and what heads the list.
//!
//! A track leaves the prepare list as its mix starts. The DJ playing, stopping or moving deck
//! A or B, the crossfader, or loading either deck by hand pauses it (see [`Takeover`]).

pub mod machine;
pub mod plan;

use crate::actions::Actions;
use crate::dto::AutoDjStatusDto;
use crate::library_service::LibraryService;
use crate::preferences::AutoDjPreferences;
use crate::state::{lock, AppState};
use crate::track_loading;
use crate::track_waveform::TrackWaveform;
pub use machine::Takeover;
use machine::{Action, DeckView, Machine, TrackView, View, DECKS};
use plan::{Audible, FadeLength};
use prisme_actions::lane::Lane;
use prisme_engine::{Command, MixMode};
use prisme_library::{CueSlot, Mark};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager};
use tracing::warn;

/// How often the decks are looked at: a mix starts at most this late (and is caught up).
const TICK: Duration = Duration::from_millis(10);
/// How often the first track of the prepare list is read again (the DJ reorders it).
const LIST_POLL: Duration = Duration::from_millis(250);

pub struct AutoDj {
    app: AppHandle,
    machine: Mutex<Machine>,
    /// Wakes the loop when the Auto DJ is turned on.
    wake: Condvar,
}

impl AutoDj {
    pub fn new(app: AppHandle, preferences: AutoDjPreferences) -> Self {
        Self { app, machine: Mutex::new(Machine::new(fade_of(preferences))), wake: Condvar::new() }
    }

    pub fn status(&self) -> AutoDjStatusDto {
        let machine = lock(&self.machine);
        AutoDjStatusDto::of(machine.status(), machine.fade())
    }

    /// Seconds before the next mix starts, while one is planned on a deck playing at `status`.
    pub fn mix_in_s(&self, status: &prisme_engine::EngineStatus) -> Option<f64> {
        let machine = lock(&self.machine);
        let at = machine.status();
        let (current, mix_at_s) = (at.current?, at.mix_at_s?);
        let deck = &status.decks[current];
        (at.state == machine::State::On && deck.playing).then(|| seconds_until(mix_at_s, deck))
    }

    /// Whether it plays or mixes.
    pub fn plays(&self) -> bool {
        matches!(lock(&self.machine).status().state, machine::State::On | machine::State::Mixing)
    }

    pub fn toggle(&self) {
        self.change(Machine::toggle);
    }

    pub fn fade_now(&self) {
        self.change(Machine::fade_now);
    }

    pub fn skip(&self) {
        self.change(Machine::skip);
    }

    pub fn set_fade(&self, preferences: AutoDjPreferences) {
        self.change(|m| m.set_fade(fade_of(preferences)));
    }

    /// The DJ acted by hand: the Auto DJ pauses if it was playing. Called at each move of a
    /// jog, the crossfader, a deck's place: nothing is woken nor told unless it paused.
    pub fn take_over(&self, takeover: Takeover) {
        let paused = {
            let mut machine = lock(&self.machine);
            let before = machine.status();
            machine.take_over(takeover);
            machine.status() != before
        };
        if paused {
            self.wake.notify_all();
            self.tell();
        }
    }

    fn change(&self, change: impl FnOnce(&mut Machine)) {
        change(&mut lock(&self.machine));
        self.wake.notify_all();
        self.tell();
    }

    /// Shows the interface the status (the lock let go first): its section moves if it changed.
    pub fn tell(&self) {
        let status = self.status();
        self.app.state::<AppState>().auto_dj.set(status);
    }

    /// Runs the Auto DJ for the whole life of the app, asleep while it is off.
    pub fn start(app: AppHandle) {
        std::thread::Builder::new()
            .name("prisme-auto-dj".into())
            .spawn(move || {
                let auto_dj = app.state::<AutoDj>();
                let mut decks = Decks::default();
                let mut list = ListHead::default();
                loop {
                    drop(
                        auto_dj
                            .wake
                            .wait_while(lock(&auto_dj.machine), |m| !m.is_on())
                            .unwrap_or_else(|e| e.into_inner()),
                    );
                    if let Some(view) = decks.view(&app, list.next(&app)) {
                        // done with the machine held: the DJ taking over meanwhile waits, then wins
                        let mut machine = lock(&auto_dj.machine);
                        let mut taken_out = Vec::new();
                        for action in machine.tick(&view) {
                            match action {
                                Action::TakeOut(path) => taken_out.push(path),
                                action => auto_dj.perform(action),
                            }
                        }
                        drop(machine);
                        for path in taken_out {
                            list.forget();
                            auto_dj.take_out(&path);
                        }
                    }
                    auto_dj.tell();
                    std::thread::sleep(TICK);
                }
            })
            .expect("cannot start the Auto DJ thread");
    }

    /// Does `action`, the machine held by the caller (a load only queued).
    fn perform(&self, action: Action) {
        let app = &self.app;
        let state = app.state::<AppState>();
        let sent = match action {
            // in turn with the DJ's actions on the deck: none once the DJ took over
            Action::Load { deck, path } => {
                let app = app.clone();
                self.app.state::<Actions>().in_turn_on(Lane::Track(deck), move || {
                    let auto_dj = app.state::<AutoDj>();
                    if !auto_dj.plays() {
                        return auto_dj.change(|m| m.loaded(deck, &path, true));
                    }
                    let loaded = match track_loading::load_on_deck(&app, deck, path.clone()) {
                        // or the DJ's own load goes there: not the track's fault
                        Ok(_) => true,
                        Err(e) => {
                            warn!("Auto DJ: {} not loaded: {e}", path.display());
                            false
                        }
                    };
                    auto_dj.change(|m| m.loaded(deck, &path, loaded));
                });
                Ok(())
            }
            Action::Cue { deck, position_s } => state.send(Command::Seek { deck, seconds: position_s }),
            Action::Start { deck, from_s, rate, snap } => {
                state.decks.change(|decks| decks[deck].pitch = rate);
                let snap = snap.then_some(Command::SyncOnce { deck });
                [
                    Some(Command::SetSyncLocked { deck, locked: false }),
                    Some(Command::SetPitch { deck, ratio: rate }),
                    Some(Command::Seek { deck, seconds: from_s }),
                    snap,
                    Some(Command::SetPlaying { deck, playing: true }),
                ]
                .into_iter()
                .flatten()
                .try_for_each(|c| state.send(c))
            }
            Action::Stop { deck } => state.send(Command::SetPlaying { deck, playing: false }),
            Action::Crossfader(position) => {
                state.crossfader.set(position);
                state.send(Command::SetCrossfader { position })
            }
            Action::TakeOut(path) => {
                self.take_out(&path);
                Ok(())
            }
        };
        if let Err(e) = sent {
            warn!("Auto DJ: {e}");
        }
    }

    /// The track at `path` taken out of the prepare list.
    fn take_out(&self, path: &Path) {
        let state = self.app.state::<AppState>();
        let library = self.app.state::<Arc<LibraryService>>();
        match library.db.remove_from_prepare(&[path]) {
            Ok(_) => crate::actions::browse::prepare_changed(&state, &library.db),
            Err(e) => warn!("Auto DJ: {} left in the prepare list: {e}", path.display()),
        }
    }
}

fn fade_of(preferences: AutoDjPreferences) -> FadeLength {
    let p = preferences.bounded();
    FadeLength { beats: p.fade_beats, seconds: p.fade_s }
}

/// The first track of the prepare list, read again now and then.
#[derive(Default)]
struct ListHead {
    next: Option<PathBuf>,
    read_at: Option<Instant>,
}

impl ListHead {
    fn next(&mut self, app: &AppHandle) -> Option<PathBuf> {
        if self.read_at.is_none_or(|at| at.elapsed() >= LIST_POLL) {
            let library = app.state::<Arc<LibraryService>>();
            match library.db.prepare_list() {
                Ok(list) => self.next = list.into_iter().next().map(|e| PathBuf::from(e.path)),
                Err(e) => warn!("Auto DJ: prepare list not read: {e}"),
            }
            self.read_at = Some(Instant::now());
        }
        self.next.clone()
    }

    /// The list changed: read it again at the next look.
    fn forget(&mut self) {
        self.read_at = None;
    }
}

/// What the decks hold, where each track is heard kept for its load (from its waveform).
#[derive(Default)]
struct Decks {
    audible: [Option<(u64, Audible)>; DECKS],
}

impl Decks {
    /// The decks and the mixer as they are; `None` while the audio is not running.
    fn view(&mut self, app: &AppHandle, next: Option<PathBuf>) -> Option<View> {
        let state = app.state::<AppState>();
        let (status, info) = {
            let mut session = lock(&state.session);
            let session = session.as_mut()?;
            (session.controller.status(), session.info.clone())
        };
        let software_mixer = state.routing(&info).mode() == MixMode::Internal;
        let settings = *lock(&state.decks);
        let tracks = lock(&state.tracks);
        let decks = std::array::from_fn(|d| {
            let deck = &status.decks[d];
            let track = tracks[d].as_ref().map(|t| TrackView {
                path: t.path.clone(),
                load_id: t.load_id,
                grid: t.grid(),
                cue_s: [CueSlot::Mark(Mark::IntroStart), CueSlot::Main]
                    .iter()
                    .find_map(|slot| t.cue(*slot).map(|c| c.position_s)),
                audible: self.audible(d, t.load_id, &t.waveform),
                outro_start_s: t.cue(CueSlot::Mark(Mark::OutroStart)).map(|c| c.position_s),
                outro_end_s: t.cue(CueSlot::Mark(Mark::OutroEnd)).map(|c| c.position_s),
            });
            DeckView {
                playing: deck.loaded && deck.playing,
                position_s: deck.position_s,
                duration_s: deck.duration_s,
                speed: deck.speed,
                bpm: deck.bpm,
                leader: deck.sync.leader,
                free: !deck.vinyl.enabled && !settings[d].passthrough,
                track,
            }
        });
        let crossfader = *lock(&state.crossfader);
        Some(View { decks, crossfader, software_mixer, next })
    }

    fn audible(&mut self, deck: usize, load_id: u64, waveform: &TrackWaveform) -> Option<Audible> {
        match self.audible[deck] {
            Some((id, audible)) if id == load_id => Some(audible),
            _ => {
                let audible = waveform.read_whole(|w| plan::audible(&w.peak, w.slices_per_second))??;
                self.audible[deck] = Some((load_id, audible));
                Some(audible)
            }
        }
    }
}

/// Seconds before a deck at `deck` reaches `at_s`, at its speed (a crawl counted as a twentieth).
fn seconds_until(at_s: f64, deck: &prisme_engine::DeckStatus) -> f64 {
    ((at_s - deck.position_s) / deck.speed.abs().max(0.05)).max(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_next_mix_comes_at_the_decks_speed() {
        let deck = |position_s, speed| prisme_engine::DeckStatus { position_s, speed, ..Default::default() };
        assert_eq!(seconds_until(70.0, &deck(60.0, 2.0)), 5.0);
        assert_eq!(seconds_until(70.0, &deck(60.0, 0.0)), 200.0, "a crawl");
        assert_eq!(seconds_until(50.0, &deck(60.0, 1.0)), 0.0, "past it");
    }
}

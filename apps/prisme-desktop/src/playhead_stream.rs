//! Tells the pages where the playhead of each deck is and when, block after block of the audio:
//! apart from the state of the application (`status_stream`), told less often and heavier to
//! take, so that the waveforms move as the tracks do. Nothing is told while nothing moves.

use crate::state::{lock, AppState};
use prisme_engine::EngineStatus;
use serde::Serialize;
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::ipc::Channel;
use tauri::{AppHandle, Manager, State, WebviewWindow};

/// How often the engine is looked at: more often than a sound card asks for a block.
const LOOK: Duration = Duration::from_millis(4);
/// The same while no page listens or no audio runs.
const IDLE: Duration = Duration::from_millis(50);

/// Where the playheads are at an instant.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct Playheads {
    /// The instant, on a clock of its own (ms).
    pub at_ms: f64,
    /// Where each deck's playhead is (s) and its speed: none without a track.
    pub decks: Vec<Option<(f64, f64)>>,
}

/// The pages listening: one a window, by its label.
pub struct PlayheadStream {
    listeners: Mutex<HashMap<String, Listener>>,
    started: Instant,
}

struct Listener {
    channel: Channel<Playheads>,
    told: Playheads,
    /// What was seen last and not told, the playheads being where they were told.
    still: Option<Playheads>,
}

impl Default for PlayheadStream {
    fn default() -> Self {
        Self { listeners: Mutex::default(), started: Instant::now() }
    }
}

/// The page of `window` listens from now on, in place of an older one.
#[tauri::command]
pub fn subscribe_playheads(
    window: WebviewWindow,
    stream: State<'_, PlayheadStream>,
    channel: Channel<Playheads>,
) {
    lock(&stream.listeners).insert(window.label().to_owned(), Listener::new(channel));
}

/// Tells the pages for the whole life of the application.
pub fn start(app: AppHandle) {
    std::thread::Builder::new()
        .name("prisme-playheads".into())
        .spawn(move || loop {
            std::thread::sleep(if app.state::<PlayheadStream>().look(&app.state()) { LOOK } else { IDLE });
        })
        .expect("cannot start the playheads");
}

impl PlayheadStream {
    /// Tells the pages where the playheads are now; whether the audio runs and one listens.
    fn look(&self, state: &AppState) -> bool {
        if lock(&self.listeners).is_empty() || state.audio_restarts() {
            return false;
        }
        let status = state.engine_status().ok();
        let runs = status.is_some();
        let seen = status.map_or_else(Playheads::default, |status| self.read(&status));
        lock(&self.listeners).retain(|_, listener| listener.tell(&seen));
        runs
    }

    fn read(&self, status: &EngineStatus) -> Playheads {
        let at = status.at.unwrap_or(self.started);
        Playheads {
            at_ms: at.saturating_duration_since(self.started).as_secs_f64() * 1000.0,
            decks: status.decks[..status.deck_count]
                .iter()
                .map(|d| d.loaded.then_some((d.position_s, d.speed)))
                .collect(),
        }
    }
}

impl Listener {
    fn new(channel: Channel<Playheads>) -> Self {
        Self { channel, told: Playheads::default(), still: None }
    }

    /// Tells `seen` if a playhead moved, after the last instant they were still, so that the page
    /// knows when they set off. Whether the page still listens (its window is gone when its
    /// channel is).
    fn tell(&mut self, seen: &Playheads) -> bool {
        if seen.at_ms == self.told.at_ms && seen.decks == self.told.decks {
            return true;
        }
        if seen.decks == self.told.decks {
            self.still = Some(seen.clone());
            return true;
        }
        self.told = seen.clone();
        self.still.take().is_none_or(|still| self.channel.send(still).is_ok())
            && self.channel.send(seen.clone()).is_ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn a_page_is_told_what_moves_and_the_instant_it_sets_off_from() {
        let sent = Arc::new(Mutex::new(Vec::new()));
        let heard = sent.clone();
        let mut listener = Listener::new(Channel::new(move |body| {
            lock(&heard).push(body.deserialize::<serde_json::Value>()?["atMs"].as_f64().unwrap());
            Ok(())
        }));
        let at = |at_ms: f64, position: f64, speed: f64| Playheads {
            at_ms,
            decks: vec![Some((position, speed)), None],
        };
        for seen in [
            at(10.0, 4.0, 0.0),
            at(20.0, 4.0, 0.0),
            at(30.0, 4.0, 0.0),
            at(40.0, 4.01, 1.0),
            at(40.0, 4.01, 1.0),
            at(50.0, 4.02, 1.0),
        ] {
            assert!(listener.tell(&seen));
        }
        assert_eq!(*lock(&sent), [10.0, 30.0, 40.0, 50.0]);
    }
}

//! A report to help understand a problem.

use crate::audio_host::AudioSession;
use crate::controllers::Controllers;
use crate::dto::AudioHealthDto;
use crate::error::AppResult;
use crate::logging;
use crate::midi_clock::MidiClock;
use crate::picked;
use crate::state::{lock, AppState};
use serde::Serialize;
use std::fmt::Write as _;
use std::io::Write;
use tauri::{AppHandle, Manager, State};
use tauri_plugin_dialog::FilePath;

const LOG_LINES: usize = 400;

/// Writes the versions, the audio setup and its health, the controllers and the end of
/// the log to the file picked.
#[tauri::command(async)]
pub fn save_diagnostics(
    app: AppHandle,
    state: State<'_, AppState>,
    controllers: State<'_, Controllers>,
    clock: State<'_, MidiClock>,
    path: FilePath,
) -> AppResult<()> {
    let mut report = format!(
        "Prisme {} on {} {}\n",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS,
        std::env::consts::ARCH
    );
    section(&mut report, "Connections", &state.preferences.get().wiring);
    let records = lock(&state.decks).map(|d| d.timecode.id);
    let _ = writeln!(
        report,
        "
Timecode records: {records:?}"
    );
    match lock(&state.session).as_ref() {
        Some(AudioSession { settings, info, stats, .. }) => {
            let _ = writeln!(report, "\nAudio running with {settings:?}");
            section(&mut report, "Audio devices", info);
            section(&mut report, "Audio health", &AudioHealthDto::from(&**stats));
        }
        None => report.push_str("\nAudio not running\n"),
    }
    let setup = controllers.setup();
    let _ = writeln!(
        report,
        "\nControllers in use: {:?}\nControls learnt: {}\nMIDI clock out: {:?}",
        setup.in_use(),
        setup.learnt().all().len(),
        clock.output_name()
    );
    let log = app.path().app_log_dir().ok().and_then(|dir| logging::latest_file(&dir));
    match log.and_then(|file| std::fs::read_to_string(&file).ok().map(|text| (file, text))) {
        Some((file, text)) => {
            let _ = write!(report, "\nEnd of {}:\n{}", file.display(), logging::tail(&text, LOG_LINES));
        }
        None => report.push_str("\nNo log file\n"),
    }
    picked::create(path)?.write_all(report.as_bytes())?;
    Ok(())
}

/// An error the page met, kept in the log so that a diagnostic report holds it: the page's
/// own console is out of reach in a published build.
#[tauri::command]
pub fn page_error(message: String) {
    tracing::error!(target: "page", "{message}");
}

fn section(report: &mut String, title: &str, value: &impl Serialize) {
    let json = serde_json::to_string_pretty(value).unwrap_or_else(|e| e.to_string());
    let _ = write!(report, "\n{title}:\n{json}\n");
}

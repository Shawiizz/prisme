use crate::audio_host;
use crate::commands::audio::start_audio;
use crate::commands::blocking;
use crate::controllers::Controllers;
use crate::dto::{PreferencesDto, TakenKeyDto, TargetDto};
use crate::error::{AppError, AppResult};
use crate::preferences::{
    is_hex_colour, DeckCount, DecksContent, JogNudge, KeyPreference, Language, Preferences, QuantizeStep,
    RecordFormat, Theme, VinylSync, WaveBand, WaveStyle,
};
use crate::shortcuts;
use crate::state::{lock, AppState};
use crate::stems_service::{self, StemsService};
use prisme_control::Target;
use serde::Deserialize;
use tauri::{AppHandle, Manager, State};

#[tauri::command]
pub fn get_preferences(state: State<'_, AppState>) -> PreferencesDto {
    PreferencesDto::of(&state)
}

/// One setting changed in the settings (the quantize and the tempo range are the actions';
/// the music folders have their own commands).
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "setting", content = "value", rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub enum Setting {
    VinylSync(VinylSync),
    PlayOnPastEnd(bool),
    AutoGain(bool),
    DeckCount(DeckCount),
    KnobMagnet(bool),
    /// The steps a cue played with quantize on starts on.
    QuantizeStep(QuantizeStep),
    JogNudge(JogNudge),
    LockControls(bool),
    ScreenOn(bool),
    RecordFormat(RecordFormat),
    CueOnLoad(bool),
    ProtectPlaying(bool),
    /// A column of the track table shown, or hidden.
    Column {
        column: String,
        shown: bool,
    },
    PauseWhilePlaying(bool),
    /// The import of another program's collection was offered, and answered.
    ImportOffered(bool),
    StemsOnLoad(bool),
    StemsGpu(bool),
    StemsFast(bool),
    Language(Option<Language>),
    Theme(Theme),
    /// The main window full screen at the next start.
    StartFullscreen(bool),
    /// What the decks' window of their own shows.
    DecksContent(DecksContent),
    /// How the waveforms are drawn.
    WaveStyle(WaveStyle),
    /// A band of the waveforms' `style` in `colour` (`#rrggbb`), the theme's if there is none.
    WaveColour {
        style: WaveStyle,
        band: WaveBand,
        colour: Option<String>,
    },
    /// New versions downloaded and put in place by themselves (a computer's).
    AutomaticUpdates(bool),
}

/// What a setting changed does beyond the preferences.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Then {
    Nothing,
    /// The tracks' levels follow.
    Levels,
    /// Another number of decks: another engine.
    Decks,
    /// Other separation models take over.
    Rechoose,
    /// A new version found is downloaded now.
    LookForUpdate,
    /// The engine takes the steps of the quantize.
    QuantizeStep(QuantizeStep),
    /// The decks play on past the end of their records, or follow them still.
    PlayOnPastEnd(bool),
}

impl Setting {
    /// Puts the setting in `p`, unless it is not one the settings offer.
    fn put(self, p: &mut Preferences) -> AppResult<Then> {
        match self {
            Setting::VinylSync(sync) => p.dj.vinyl_sync = sync,
            Setting::PlayOnPastEnd(on) => {
                p.dj.play_on_past_end = on;
                return Ok(Then::PlayOnPastEnd(on));
            }
            Setting::AutoGain(on) => {
                p.dj.auto_gain = on;
                return Ok(Then::Levels);
            }
            Setting::DeckCount(count) => {
                let then = if count == p.dj.deck_count { Then::Nothing } else { Then::Decks };
                p.dj.deck_count = count;
                return Ok(then);
            }
            Setting::KnobMagnet(on) => p.dj.knob_magnet = on,
            Setting::QuantizeStep(step) => {
                p.dj.quantize_step = step;
                return Ok(Then::QuantizeStep(step));
            }
            Setting::JogNudge(nudge) => p.dj.jog_nudge = nudge,
            Setting::LockControls(on) => p.dj.lock_controls = on,
            Setting::ScreenOn(on) => p.dj.screen_on = on,
            Setting::RecordFormat(format) => p.dj.record_format = format,
            Setting::CueOnLoad(on) => p.dj.cue_on_load = on,
            Setting::ProtectPlaying(on) => p.dj.protect_playing = on,
            Setting::Column { column, shown } => {
                let hidden = &mut p.library.hidden_columns;
                if shown {
                    hidden.retain(|hidden| *hidden != column);
                } else if !hidden.contains(&column) {
                    hidden.push(column);
                }
            }
            Setting::PauseWhilePlaying(on) => p.library.pause_while_playing = on,
            Setting::ImportOffered(on) => p.library.import_offered = on,
            Setting::StemsOnLoad(on) => p.library.separate_on_load = Some(on),
            Setting::StemsGpu(on) => p.library.stems_gpu = on,
            Setting::StemsFast(on) => {
                return Ok(if stems_service::choose_fast(p, on) { Then::Rechoose } else { Then::Nothing });
            }
            Setting::Language(language) => p.ui.language = language,
            Setting::Theme(theme) => p.ui.theme = theme,
            Setting::StartFullscreen(on) => p.ui.start_fullscreen = on,
            Setting::DecksContent(content) => p.ui.decks_content = content,
            Setting::WaveStyle(style) => p.ui.waveform.style = style,
            Setting::WaveColour { style, band, colour } => {
                if colour.as_deref().is_some_and(|c| !is_hex_colour(c)) {
                    return Err(AppError::Other("a colour is written #rrggbb".into()));
                }
                let colours = match style {
                    WaveStyle::Rekordbox => &mut p.ui.waveform.rekordbox,
                    WaveStyle::Prisme => &mut p.ui.waveform.prisme,
                };
                colours.set(band, colour.map(|c| c.to_ascii_lowercase()));
            }
            Setting::AutomaticUpdates(on) => {
                p.updates.automatic = on;
                return Ok(if on { Then::LookForUpdate } else { Then::Nothing });
            }
        }
        Ok(Then::Nothing)
    }
}

/// Off the main thread: another number of decks restarts the audio.
#[tauri::command]
pub async fn set_preference(app: AppHandle, setting: Setting) -> AppResult<()> {
    blocking(move || {
        let state = app.state::<AppState>();
        let then = change(&state, setting)?;
        match then {
            Then::Nothing => {}
            Then::Levels => state.apply_levels()?,
            Then::Decks => {
                // the audio starts again with them, the tracks staying on the decks there still are
                let decks = state.decks_in_use();
                lock(&state.tracks)[decks..].fill_with(|| None);
                app.state::<Controllers>().follow_cables(&app, &state);
                let running = lock(&state.session).as_ref().map(|s| s.settings.clone());
                if let Some(running) = running {
                    // the cables of the new decks may open more of the devices
                    let wired = state.rig_settings();
                    let settings = if audio_host::devices_available(&wired) { wired } else { running };
                    start_audio(&state, &settings)?;
                }
                state.apply_levels()?;
            }
            Then::Rechoose => app.state::<StemsService>().rechosen(),
            Then::QuantizeStep(step) => {
                state.send_if_running(prisme_engine::Command::SetQuantizeStep { beats: step.beats() })?
            }
            Then::PlayOnPastEnd(enabled) => {
                state.send_if_running(prisme_engine::Command::PlayOnPastEnd { enabled })?
            }
            Then::LookForUpdate => {
                #[cfg(desktop)]
                let _ = app.state::<crate::updates::Updates>().look();
            }
        }
        Ok(())
    })
    .await
}

/// `setting` put in the preferences of `state`, the interface hearing of it.
fn change(state: &AppState, setting: Setting) -> AppResult<Then> {
    let mut put = Ok(Then::Nothing);
    state.update_settings(|p| put = setting.put(p));
    put
}

/// `keys` given to `control` (none: those Prisme gives it), taken from the actions that have
/// them once the DJ says so (`take`): until then they are told back, nothing changed.
#[tauri::command]
pub fn set_keys(
    state: State<'_, AppState>,
    control: String,
    keys: Option<Vec<KeyPreference>>,
    take: bool,
) -> AppResult<Vec<TakenKeyDto>> {
    give_keys(&state, &control, keys, take)
}

fn give_keys(
    state: &AppState,
    control: &str,
    keys: Option<Vec<KeyPreference>>,
    take: bool,
) -> AppResult<Vec<TakenKeyDto>> {
    if !shortcuts::keyed(control) {
        return Err(AppError::Other(format!("no key presses {control}")));
    }
    let keys = keys.unwrap_or_else(|| shortcuts::default_keys(control));
    let mut taken = Vec::new();
    state.update_settings(|p| {
        taken = shortcuts::conflicts(&shortcuts::effective(&p.keys), control, &keys);
        if take || taken.is_empty() {
            p.keys = shortcuts::assign(&p.keys, control, &keys);
        }
    });
    if take {
        return Ok(Vec::new());
    }
    let decks = state.decks_in_use();
    let action = |control: &str| control.parse::<Target>().ok().map(|t| TargetDto::of(&t, decks));
    Ok(taken
        .into_iter()
        .map(|shortcut| TakenKeyDto { action: action(&shortcut.control), shortcut })
        .collect())
}

/// Every action back to the keys Prisme gives it.
#[tauri::command]
pub fn reset_keys(state: State<'_, AppState>) {
    state.update_settings(|p| p.keys.clear());
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::preferences::DjPreferences;

    fn state() -> AppState {
        AppState::new(prisme_session::JsonFile::in_memory(Default::default()))
    }

    fn setting(json: serde_json::Value) -> Setting {
        serde_json::from_value(json).unwrap()
    }

    #[test]
    fn keys_another_action_has_are_told_until_the_dj_says_to_take_them() {
        let state = state();
        let a = KeyPreference { code: "KeyA".into(), ctrl: false, shift: false };
        let taken = give_keys(&state, "deck1.play", Some(vec![a.clone()]), false).unwrap();
        assert_eq!(taken.iter().map(|s| s.shortcut.control.as_str()).collect::<Vec<_>>(), ["deck1.cue"]);
        assert_eq!(
            taken[0].action.as_ref().map(|a| a.label.clone()),
            Some("deck1.cue".parse::<Target>().unwrap().label())
        );
        assert!(state.preferences.read(|p| p.keys.is_empty()), "nothing changed yet");
        assert_eq!(give_keys(&state, "deck1.play", Some(vec![a.clone()]), true).unwrap(), []);
        let shown = PreferencesDto::of(&state);
        assert_eq!(shown.changed, ["deck1.cue", "deck1.play"]);
        let play: Vec<_> = shown.shortcuts.iter().filter(|s| s.shortcut.control == "deck1.play").collect();
        assert_eq!(play.len(), 1);
        assert_eq!(play[0].shortcut.key, a);
        give_keys(&state, "deck1.cue", None, true).unwrap();
        give_keys(&state, "deck1.play", None, false).unwrap();
        assert!(state.preferences.read(|p| p.keys.is_empty()), "both back to their defaults");
        assert!(give_keys(&state, "mixer.crossfader", None, false).is_err(), "no key presses a fader");
    }

    #[test]
    fn a_key_taken_from_an_action_left_out_of_the_list_says_what_it_does() {
        let state = state();
        let r = KeyPreference { code: "KeyR".into(), ctrl: true, shift: true };
        give_keys(&state, "deck1.loop.2", Some(vec![r.clone()]), true).unwrap();
        let taken = give_keys(&state, "deck1.play", Some(vec![r]), false).unwrap();
        let loop_2: Target = "deck1.loop.2".parse().unwrap();
        assert_eq!(taken[0].action.as_ref().map(|a| a.label.clone()), Some(loop_2.label()));
    }

    #[test]
    fn the_keys_of_decks_not_in_use_do_nothing() {
        let state = state();
        let in_use = |control: &str| {
            PreferencesDto::of(&state)
                .shortcuts
                .iter()
                .find(|s| s.shortcut.control == control)
                .unwrap()
                .in_use
        };
        assert!(in_use("deck2.play") && !in_use("deck3.play") && in_use("library.load"));
        change(&state, Setting::DeckCount(DeckCount::Four)).unwrap();
        assert!(in_use("deck3.play"));
    }

    #[test]
    fn a_setting_changes_itself_alone() {
        let state = state();
        let before = state.preferences.get();
        change(&state, setting(serde_json::json!({ "setting": "cueOnLoad", "value": true }))).unwrap();
        let after = state.preferences.get();
        assert!(after.dj.cue_on_load);
        assert_eq!(DjPreferences { cue_on_load: false, ..after.dj }, before.dj, "the rest as it was");
        assert_eq!(after.library, before.library);
    }

    #[test]
    fn a_column_is_shown_or_hidden_alone() {
        let state = state();
        let column = |column: &str, shown| Setting::Column { column: column.into(), shown };
        let hidden = || state.preferences.read(|p| p.library.hidden_columns.clone());
        change(&state, column("album", false)).unwrap();
        change(&state, column("year", false)).unwrap();
        change(&state, column("album", false)).unwrap();
        assert_eq!(hidden(), ["album", "year"]);
        change(&state, column("album", true)).unwrap();
        assert_eq!(hidden(), ["year"]);
    }

    #[test]
    fn a_waveform_colour_is_kept_by_style_and_band_or_given_back_to_the_theme() {
        let state = state();
        let colour = |style, band, colour: Option<&str>| Setting::WaveColour {
            style,
            band,
            colour: colour.map(Into::into),
        };
        let look = || state.preferences.read(|p| p.ui.waveform.clone());
        change(&state, colour(WaveStyle::Prisme, WaveBand::Mid, Some("#A6E25C"))).unwrap();
        change(&state, colour(WaveStyle::Rekordbox, WaveBand::Low, Some("#112233"))).unwrap();
        assert_eq!(look().prisme.mid.as_deref(), Some("#a6e25c"));
        assert_eq!(look().rekordbox.low.as_deref(), Some("#112233"));
        assert_eq!(look().prisme.low, None);
        change(&state, colour(WaveStyle::Prisme, WaveBand::Mid, None)).unwrap();
        assert_eq!(look().prisme.mid, None);
        change(&state, Setting::WaveStyle(WaveStyle::Prisme)).unwrap();
        assert_eq!(look().style, WaveStyle::Prisme);
    }

    #[test]
    fn a_waveform_colour_that_is_not_a_hex_colour_is_refused() {
        let state = state();
        for bad in ["red", "#12345", "#12345g", "112233", "url(x)"] {
            let colour = Setting::WaveColour {
                style: WaveStyle::Prisme,
                band: WaveBand::Low,
                colour: Some(bad.into()),
            };
            assert!(change(&state, colour).is_err(), "{bad}");
        }
        assert_eq!(state.preferences.read(|p| p.ui.waveform.clone()), Default::default());
    }

    #[test]
    fn a_setting_the_settings_do_not_offer_is_refused() {
        let read = |value| serde_json::from_value::<Setting>(value);
        assert!(read(serde_json::json!({ "setting": "deckCount", "value": 3 })).is_err());
        assert!(read(serde_json::json!({ "setting": "language", "value": "de" })).is_err());
        let state = state();
        assert_eq!(change(&state, Setting::DeckCount(DeckCount::Four)).unwrap(), Then::Decks);
        assert_eq!(change(&state, Setting::DeckCount(DeckCount::Four)).unwrap(), Then::Nothing);
    }

    #[test]
    fn what_a_setting_does_beyond_itself_happens_once_it_changes() {
        let state = state();
        let fast = state.preferences.read(|p| p.library.stems_fast);
        assert_eq!(change(&state, Setting::StemsFast(fast)).unwrap(), Then::Nothing);
        assert_eq!(change(&state, Setting::StemsFast(!fast)).unwrap(), Then::Rechoose);
    }

    #[test]
    fn the_import_offered_at_the_first_start_is_remembered_and_shown_to_the_interface() {
        let state = state();
        assert!(!PreferencesDto::of(&state).library.import_offered);
        let setting: Setting =
            serde_json::from_value(serde_json::json!({ "setting": "importOffered", "value": true })).unwrap();
        change(&state, setting).unwrap();
        assert!(PreferencesDto::of(&state).library.import_offered);
        assert!(state.preferences.read(|p| p.library.import_offered));
    }

    #[test]
    fn the_interface_hears_of_a_setting_changed_with_the_rest_of_the_settings() {
        let state = state();
        let before = state.revision();
        change(&state, Setting::StartFullscreen(true)).unwrap();
        change(&state, Setting::DecksContent(DecksContent::Waves)).unwrap();
        let moved = state.moved_since(before);
        assert!(moved.contains(&crate::state::Section::Settings), "{moved:?}");
        let shown = PreferencesDto::of(&state);
        assert!(shown.ui.start_fullscreen);
        assert_eq!(shown.ui.decks_content, DecksContent::Waves);
        assert_eq!(shown.choices.deck_counts, [2, 4]);
    }
}

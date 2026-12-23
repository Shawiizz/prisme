//! What the user chooses once and finds again at the next start.

use crate::dto::{AudioSettings, HeadphonesOutputDto, SavedFxChain};
use prisme_audio_io::base_device_name;
use prisme_engine::MAX_DECKS;
use prisme_engine::{CrossfaderCurve, InputChannels, MixMode, RecordSource, Rpm, VinylMode};
use prisme_timecode::{TimecodeFormat, SERATO_CV02_A};
use serde::{Deserialize, Deserializer, Serialize};
use std::collections::BTreeMap;
use std::ops::RangeInclusive;
use std::path::Path;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Preferences {
    pub audio: AudioSettings,
    /// How the sound, the turntables and the controllers are wired.
    pub rig: prisme_rig::Rig,
    #[serde(deserialize_with = "decks_of")]
    pub decks: [DeckPreferences; MAX_DECKS],
    pub dj: DjPreferences,
    pub mixer: MixerPreferences,
    pub library: LibraryPreferences,
    pub auto_dj: AutoDjPreferences,
    /// The keyboard keys the DJ changed, by action (the interface's control ids): the actions
    /// left out keep the keys Prisme gives them, an empty list takes them off.
    pub keys: BTreeMap<String, Vec<KeyPreference>>,
    /// Sound cards the DJ chose not to use when plugged in, as their system tells them apart
    /// ([`Card::id`](prisme_audio_io::Card)): not offered again.
    pub declined_sound_cards: Vec<String>,
    pub ui: UiPreferences,
    pub updates: UpdatePreferences,
    /// The chains of effects the DJ saved, in the order saved.
    pub fx_chains: Vec<SavedFxChain>,
    /// The audio set up on each sound card, the last first: put back when the card is plugged in
    /// again, or at the start when the one saved is not there.
    pub audio_setups: Vec<AudioSetup>,
}

/// The audio the DJ set up on a sound card.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioSetup {
    /// The card, by the name of its model wherever it is plugged (see [`base_device_name`]).
    pub card: String,
    pub audio: AudioSettings,
}

/// The sound cards whose setups are kept, the last set up.
const SETUPS_KEPT: usize = 8;

/// Whether the cards named `a` and `b` are one model: the same name wherever they are plugged, or
/// one inside the other ("UMC404HD 192k", "USB Audio (UMC404HD 192k)").
fn same_card(a: &str, b: &str) -> bool {
    let (a, b) = (base_device_name(a), base_device_name(b));
    let (short, long) = if a.len() <= b.len() { (&a, &b) } else { (&b, &a) };
    short.len() >= 3 && long.contains(short.as_str())
}

/// How a computer brings Prisme's new versions.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct UpdatePreferences {
    /// Downloaded and put in place by themselves, for the next start; else when the DJ asks.
    pub automatic: bool,
}

impl Default for UpdatePreferences {
    fn default() -> Self {
        Self { automatic: true }
    }
}

/// How the interface shows itself, chosen in it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct UiPreferences {
    /// Else the system's.
    pub language: Option<Language>,
    pub theme: Theme,
    /// The main window full screen at the start, not only filling its screen.
    pub start_fullscreen: bool,
    /// The screen the decks are on in a window of their own (its id, see `list_screens`), else
    /// they are in the main window alone.
    pub decks_screen: Option<String>,
    /// What that window shows.
    pub decks_content: DecksContent,
    /// How close the scrolling waveforms show the tracks: each step in shows √2 times less of
    /// them, 0 their own 10 seconds (see [`UiPreferences::WAVEFORM_ZOOMS`]).
    pub waveform_zoom: i8,
    /// How the waveforms are drawn, and in which colours.
    pub waveform: WaveformLook,
}

impl UiPreferences {
    /// The steps the waveforms zoom by, out and in.
    pub const WAVEFORM_ZOOMS: RangeInclusive<i8> = -3..=3;
}

/// How the waveforms are drawn.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct WaveformLook {
    pub style: WaveStyle,
    /// The colours of the nested bands of the `Rekordbox` style.
    pub rekordbox: WaveColours,
    /// The colours of the spectrum of the `Prisme` style.
    pub prisme: WaveColours,
}

/// The way a waveform is drawn.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub enum WaveStyle {
    /// Three bands nested, as rekordbox draws them: the bass behind, the mids over it, the
    /// highs at the core.
    #[default]
    Rekordbox,
    /// One outline, in the colour of what plays: the bass, the mids and the highs mixed as
    /// light through a prism.
    Prisme,
}

/// The three bands of the music.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub enum WaveBand {
    Low,
    Mid,
    High,
}

/// The colours chosen for the bands of a waveform (`#rrggbb`), the theme's where there is none.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct WaveColours {
    pub low: Option<String>,
    pub mid: Option<String>,
    pub high: Option<String>,
}

impl WaveColours {
    pub fn set(&mut self, band: WaveBand, colour: Option<String>) {
        *match band {
            WaveBand::Low => &mut self.low,
            WaveBand::Mid => &mut self.mid,
            WaveBand::High => &mut self.high,
        } = colour;
    }
}

/// Whether `colour` is written `#rrggbb`.
pub fn is_hex_colour(colour: &str) -> bool {
    colour.len() == 7 && colour.starts_with('#') && colour[1..].bytes().all(|b| b.is_ascii_hexdigit())
}

/// What the decks' window of their own shows.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub enum DecksContent {
    /// The waveforms, and the decks and the mixer under them.
    #[default]
    WavesAndDecks,
    /// The waveforms alone, for a DJ whose hands are on a controller.
    Waves,
}

/// The colours of the interface.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub enum Theme {
    /// Dark, for a booth.
    #[default]
    Dark,
    /// Light, for daylight.
    Light,
    /// Black and white: the most contrast.
    Contrast,
    /// Dark or light as the system is.
    System,
}

/// A language of the interface.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub enum Language {
    En,
    Fr,
}

/// A key of the keyboard (`KeyboardEvent.code`, so the layout does not matter), with the
/// modifiers held: Control is Command on a Mac.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS), ts(rename = "Key"))]
pub struct KeyPreference {
    pub code: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub ctrl: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub shift: bool,
}

/// The decks a file holds, fewer than there are (two, before there could be four): the
/// others take the defaults.
fn decks_of<'de, D: Deserializer<'de>>(file: D) -> Result<[DeckPreferences; MAX_DECKS], D::Error> {
    let mut saved = Vec::<DeckPreferences>::deserialize(file)?.into_iter();
    Ok(std::array::from_fn(|_| saved.next().unwrap_or_default()))
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct DeckPreferences {
    pub vinyl_enabled: bool,
    pub vinyl_mode: VinylMode,
    pub rpm: Rpm,
    /// A lead-in chosen for the deck's record, else the record's own. Under a name of its
    /// own: before records had theirs, every file held a lead-in of 0.
    #[serde(rename = "chosenLeadInS")]
    pub lead_in_s: Option<f64>,
    /// The turntable's left and right channels are crossed.
    pub swap_channels: bool,
    /// The record on its turntable (a timecode format's id), once chosen.
    pub timecode: Option<String>,
    /// The pitch stays when the speed changes.
    pub key_lock: bool,
    /// Software mixer: the channel fader raised from closed plays the deck, closed it stops
    /// it on its cue point.
    pub fader_start: bool,
    /// The range of the deck's tempo fader, if it has one of its own; else the general one
    /// ([`DjPreferences::pitch_range`]), as every deck had before.
    pub pitch_range: Option<f64>,
    /// Sound file in each sampler slot.
    pub samples: Vec<Option<String>>,
    /// The level of the deck's sampler (linear).
    pub sampler_gain: f32,
    /// The deck's size in beats: what its jumps go by, what its sized loop lasts.
    pub size_beats: f64,
}

impl DeckPreferences {
    /// The sizes a deck can have, in beats.
    pub const SIZE_BEATS: RangeInclusive<f64> = 1.0 / 16.0..=64.0;
    const DEFAULT_SIZE_BEATS: f64 = 4.0;

    /// The deck's size, the default if the file holds one out of reach.
    pub fn size(&self) -> f64 {
        if Self::SIZE_BEATS.contains(&self.size_beats) {
            self.size_beats
        } else {
            Self::DEFAULT_SIZE_BEATS
        }
    }

    /// The record on its turntable: the first Prisme reads if none was chosen, or one it
    /// does not know.
    pub fn timecode_format(&self) -> &'static TimecodeFormat {
        self.timecode.as_deref().and_then(TimecodeFormat::by_id).unwrap_or(&SERATO_CV02_A)
    }

    /// The level of the deck's sampler, unity if the file holds none that can be.
    pub fn sampler_level(&self) -> f32 {
        if self.sampler_gain.is_finite() && self.sampler_gain >= 0.0 {
            self.sampler_gain
        } else {
            1.0
        }
    }
}

impl Default for DeckPreferences {
    fn default() -> Self {
        Self {
            vinyl_enabled: false,
            vinyl_mode: VinylMode::default(),
            rpm: Rpm::default(),
            lead_in_s: None,
            swap_channels: false,
            timecode: None,
            key_lock: false,
            fader_start: false,
            pitch_range: None,
            samples: Vec::new(),
            sampler_gain: 1.0,
            size_beats: Self::DEFAULT_SIZE_BEATS,
        }
    }
}

/// What SYNC does on a record in relative mode.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS), ts(rename = "VinylSyncMode"))]
pub enum VinylSync {
    #[default]
    Once,
    Locked,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct DjPreferences {
    pub vinyl_sync: VinylSync,
    /// Past the end of their records, the decks play on by themselves.
    pub play_on_past_end: bool,
    pub quantize: bool,
    /// The steps of the grid a cue played with quantize on starts on.
    pub quantize_step: QuantizeStep,
    /// Range of the tempo faders of the decks without one of their own (0.08 = ±8 %).
    pub pitch_range: f64,
    /// Every track played at the same loudness (see `LoadedTrack::level`).
    pub auto_gain: bool,
    pub deck_count: DeckCount,
    /// The knobs with a middle (a mark at their top) hold there when turned through it.
    pub knob_magnet: bool,
    /// On a phone, the decks play and pause from its lock screen and its notifications.
    pub lock_controls: bool,
    /// The screen stays on while Prisme is in sight, not only while a deck plays.
    pub screen_on: bool,
    /// The file a recording of the set is written in.
    pub record_format: RecordFormat,
    /// The headphones go to the deck a track is loaded on, alone.
    pub cue_on_load: bool,
    /// A load onto a deck that plays is refused, rather than asked about.
    pub protect_playing: bool,
}

/// How finely quantize divides the beat for the cues played: the steps they start on, set on
/// the beat still. Finer, cues pressed in a row follow each other faster.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub enum QuantizeStep {
    #[default]
    Beat,
    Half,
    Quarter,
    Eighth,
}

impl QuantizeStep {
    pub fn beats(self) -> f64 {
        match self {
            Self::Beat => 1.0,
            Self::Half => 0.5,
            Self::Quarter => 0.25,
            Self::Eighth => 0.125,
        }
    }
}

/// The words of a driver's name that say nothing of its card.
const DRIVER_WORDS: [&str; 7] = ["asio", "driver", "audio", "usb", "sound", "device", "interface"];

/// Whether the driver named `driver` is likely the card `card`'s own: a word of its name
/// begins one of the card's ("UMC ASIO Driver", "UMC404HD 192k").
fn driver_of(driver: &str, card: &str) -> bool {
    let words = |name: &str| -> Vec<String> {
        let lower = name.to_lowercase();
        lower
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| w.len() >= 3 && !DRIVER_WORDS.contains(w))
            .map(str::to_owned)
            .collect()
    };
    let card = words(card);
    words(driver).iter().any(|w| card.iter().any(|c| c.starts_with(w.as_str())))
}

impl Preferences {
    /// Keeps `audio` as the setup of the card `card` (its name).
    pub fn remember_setup(&mut self, card: &str, audio: &AudioSettings) {
        let card = base_device_name(card);
        self.audio_setups.retain(|s| s.card != card);
        let audio = AudioSettings { simulate: false, ..audio.clone() };
        self.audio_setups.insert(0, AudioSetup { card, audio });
        self.audio_setups.truncate(SETUPS_KEPT);
    }

    /// The setup kept for the card `card` (its name): of the card itself, else of a driver of
    /// its own, named apart from it ("UMC ASIO Driver" for "UMC404HD 192k").
    pub fn setup_of(&self, card: &str) -> Option<&AudioSettings> {
        let own_driver = |s: &AudioSetup| s.audio.backend.one_device() && driver_of(&s.card, card);
        let setup = self.audio_setups.iter().find(|s| same_card(&s.card, card));
        setup.or_else(|| self.audio_setups.iter().find(|s| own_driver(s))).map(|s| &s.audio)
    }

    /// Takes over what a file from an older Prisme kept elsewhere: the record every turntable
    /// had goes to each without one of its own, the separation on load is settled (see
    /// [`LibraryPreferences::settle`]). `true` if something changed.
    pub fn settle(&mut self) -> bool {
        let library = self.library.settle();
        let timecode = self.audio.timecode_before.take();
        for deck in self.decks.iter_mut().filter(|d| d.timecode.is_none()) {
            deck.timecode.clone_from(&timecode);
        }
        library || timecode.is_some()
    }

    /// The range of the tempo fader of `deck`: its own, else the general one.
    pub fn tempo_range(&self, deck: usize) -> f64 {
        self.decks[deck].pitch_range.unwrap_or(self.dj.pitch_range)
    }
}

impl DjPreferences {
    /// The decks of the engine.
    pub fn decks(&self) -> usize {
        self.deck_count.into()
    }
}

/// The file a recording of the set is written in.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub enum RecordFormat {
    /// Lossless, about half the size of a WAV file.
    #[default]
    Flac,
    /// Read by every program.
    Wav,
}

/// Two decks, or four. Saved as the number, as the interface has it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "usize", into = "usize")]
#[cfg_attr(test, derive(ts_rs::TS), ts(as = "usize"))]
pub enum DeckCount {
    #[default]
    Two,
    Four,
}

impl TryFrom<usize> for DeckCount {
    type Error = String;

    fn try_from(count: usize) -> Result<Self, String> {
        match count {
            2 => Ok(DeckCount::Two),
            4 => Ok(DeckCount::Four),
            count => Err(format!("no {count} decks")),
        }
    }
}

impl From<DeckCount> for usize {
    fn from(count: DeckCount) -> Self {
        match count {
            DeckCount::Two => 2,
            DeckCount::Four => 4,
        }
    }
}

impl Default for DjPreferences {
    fn default() -> Self {
        Self {
            vinyl_sync: VinylSync::Once,
            play_on_past_end: false,
            quantize: true,
            quantize_step: QuantizeStep::Beat,
            pitch_range: 0.08,
            auto_gain: true,
            deck_count: DeckCount::Two,
            knob_magnet: true,
            lock_controls: true,
            screen_on: true,
            record_format: RecordFormat::Flac,
            cue_on_load: false,
            protect_playing: false,
        }
    }
}

/// How the Auto DJ mixes (it is off at each start).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct AutoDjPreferences {
    /// Length of a mix between two tracks with a beat grid.
    pub fade_beats: u32,
    /// Length of a mix when one has none.
    pub fade_s: f64,
}

impl AutoDjPreferences {
    pub const MAX_BEATS: u32 = 128;
    pub const MAX_S: f64 = 60.0;
    /// The lengths offered, in beats and in seconds.
    pub const FADE_BEATS: [u32; 4] = [8, 16, 32, 64];
    pub const FADE_SECONDS: [f64; 4] = [5.0, 10.0, 15.0, 30.0];

    /// The lengths a mix can have: at least a beat or a second, at most a long blend.
    pub fn bounded(self) -> Self {
        let fade_s = if self.fade_s.is_finite() { self.fade_s.clamp(1.0, Self::MAX_S) } else { 10.0 };
        Self { fade_beats: self.fade_beats.clamp(1, Self::MAX_BEATS), fade_s }
    }
}

impl MixerPreferences {
    /// How far the music can duck under the microphone (dB).
    pub const TALKOVER_DEPTHS: [f32; 4] = [-6.0, -12.0, -18.0, -24.0];
}

impl Default for AutoDjPreferences {
    fn default() -> Self {
        Self { fade_beats: 16, fade_s: 10.0 }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct MixerPreferences {
    pub mode: MixMode,
    /// On the sound card of a controller with no mixer of its own (a DDJ-SB2), Prisme mixes,
    /// whatever `mode` says.
    pub all_in_one_mixes: bool,
    pub headphones: HeadphonesOutputDto,
    /// Headphones: 0 = cued decks only, 1 = master only.
    pub cue_mix: f32,
    /// Headphones: the cue on the left and the master on the right, each in mono.
    pub split_cue: bool,
    pub headphone_gain: f32,
    pub crossfader_curve: CrossfaderCurve,
    /// The crossfader's sides swapped.
    pub crossfader_reverse: bool,
    /// Master limiter (adds 1 ms of latency to the software mixer).
    pub limiter: bool,
    /// The master's level (linear).
    pub main_gain: f32,
    /// -1 = the master on the left only, 1 = on the right only.
    pub balance: f32,
    /// The first output of the booth monitors, if they are plugged in.
    pub booth: Option<usize>,
    pub booth_gain: f32,
    pub mic: LivePreferences,
    pub aux: LivePreferences,
    /// While the microphone is on, the music ducks by [`MixerPreferences::talkover_depth_db`].
    pub talkover: bool,
    pub talkover_depth_db: f32,
    /// What was recorded last: what a recording started without asking takes again.
    pub record_source: Option<RecordSource>,
}

/// Where a live source comes in, and how loud. Off again at each start.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct LivePreferences {
    pub input: Option<InputChannels>,
    pub level: f32,
}

impl Default for LivePreferences {
    fn default() -> Self {
        Self { input: None, level: 1.0 }
    }
}

impl Default for MixerPreferences {
    fn default() -> Self {
        Self {
            // a phone mixes itself: the controller plugged into it only sends what its
            // faders and knobs do
            mode: if cfg!(mobile) { MixMode::Internal } else { MixMode::External },
            all_in_one_mixes: true,
            headphones: HeadphonesOutputDto::Auto,
            cue_mix: 0.0,
            split_cue: false,
            headphone_gain: 1.0,
            crossfader_curve: CrossfaderCurve::Smooth,
            crossfader_reverse: false,
            limiter: true,
            main_gain: 1.0,
            balance: 0.0,
            booth: None,
            booth_gain: 1.0,
            mic: LivePreferences::default(),
            aux: LivePreferences::default(),
            talkover: false,
            talkover_depth_db: -18.0,
            record_source: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct LibraryPreferences {
    /// The music folders (the system's, a USB key, a drive, a sets folder), in the order they
    /// were added. Not read on iOS, which lets Prisme read its own documents only.
    pub folders: Vec<String>,
    /// The system's music folder was put in the list, once, at the first start: taken out
    /// since, it stays out.
    pub folders_seeded: bool,
    /// Folders in the music folders left out of the library, with what they hold.
    pub excluded: Vec<String>,
    pub last_folder: Option<String>,
    /// Columns of the track list the DJ hid (frontend ids).
    pub hidden_columns: Vec<String>,
    /// The import of another program's collection was offered at the first start, and answered.
    pub import_offered: bool,
    /// The background analysis of the music folder waits while a deck plays.
    pub pause_while_playing: bool,
    /// A track loaded on a deck is separated right away, before the library's; one put in
    /// the prepare list in the background. Not chosen: on a computer with a graphics card only
    /// (see `stems_service::separates_on_load`).
    #[serde(rename = "stemsOnLoad")]
    pub separate_on_load: Option<bool>,
    /// The same as saved before it could be left open, when on was what nobody chose (see
    /// [`LibraryPreferences::settle`]).
    #[serde(rename = "separateOnLoad", skip_serializing)]
    #[cfg_attr(test, ts(skip))]
    separate_on_load_before: Option<bool>,
    /// The separation runs on the graphics chip when there is one worth it (else on the
    /// processor alone, minutes a track).
    pub stems_gpu: bool,
    /// The small separation models, faster, rather than the large ones (a phone's default).
    pub stems_fast: bool,
}

impl LibraryPreferences {
    /// Puts `system_root`, the system's music folder, first in the music folders the first
    /// time it is asked. `true` if something changed.
    pub fn seed_folders(&mut self, system_root: &Path) -> bool {
        if self.folders_seeded {
            return false;
        }
        self.folders_seeded = true;
        let root = system_root.display().to_string();
        self.folders.retain(|folder| *folder != root);
        self.folders.insert(0, root);
        true
    }

    /// Takes over the choice of a file saved before it could be left open: off was chosen
    /// and stays, on was the default and is left open. `true` if something changed.
    pub fn settle(&mut self) -> bool {
        match self.separate_on_load_before.take() {
            Some(false) if self.separate_on_load.is_none() => {
                self.separate_on_load = Some(false);
                true
            }
            before => before.is_some(),
        }
    }
}

impl Default for LibraryPreferences {
    fn default() -> Self {
        Self {
            folders: Vec::new(),
            folders_seeded: false,
            excluded: Vec::new(),
            last_folder: None,
            hidden_columns: Vec::new(),
            import_offered: false,
            pause_while_playing: true,
            separate_on_load: None,
            separate_on_load_before: None,
            stems_gpu: true,
            stems_fast: cfg!(mobile),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_of_0_6_keeps_its_settings_its_sound_card_chosen_again() {
        let p: Preferences = serde_json::from_str(
            r#"{
                "audio": { "outputDevice": "Speakers", "inputDevice": "Line In", "bufferFrames": 256 },
                "declinedCards": ["A card"],
                "dj": { "vinylSync": "locked" },
                "ui": { "language": "fr", "screenBelow": true }
            }"#,
        )
        .unwrap();
        assert_eq!((p.audio.output, p.audio.input, p.audio.buffer_frames), (None, None, Some(256)));
        assert!(p.declined_sound_cards.is_empty());
        assert_eq!(p.dj.vinyl_sync, VinylSync::Locked);
        assert_eq!(p.ui.language, Some(Language::Fr));
    }

    #[test]
    fn the_options_an_older_file_kept_that_no_longer_exist_are_ignored() {
        let p: Preferences = serde_json::from_str(
            r#"{ "library": { "writeTags": true, "replaceTags": true, "hideDuplicates": true, "pauseWhilePlaying": false } }"#,
        )
        .unwrap();
        assert!(!p.library.pause_while_playing);
        assert!(
            !serde_json::to_string(&p).unwrap().contains("riteTags")
                && !serde_json::to_string(&p).unwrap().contains("ideDuplicates")
        );
    }

    #[test]
    fn the_systems_music_folder_is_put_in_the_list_once() {
        let system = Path::new("C:/Users/dj/Music");
        let mut library = LibraryPreferences::default();
        assert!(library.seed_folders(system));
        assert_eq!(library.folders, ["C:/Users/dj/Music"]);
        library.folders.clear();
        assert!(!library.seed_folders(system), "taken out, it stays out");
        assert!(library.folders.is_empty());
    }

    #[test]
    fn a_library_of_before_the_list_had_one_keeps_its_added_folders_after_the_systems() {
        let mut p: Preferences = serde_json::from_str(
            r#"{ "library": { "musicFolder": "D:/Sets", "folders": ["E:/", "C:/Users/dj/Music"] } }"#,
        )
        .unwrap();
        assert!(!p.library.folders_seeded);
        assert!(p.library.seed_folders(Path::new("C:/Users/dj/Music")));
        assert_eq!(p.library.folders, ["C:/Users/dj/Music", "E:/"]);
    }

    #[test]
    fn a_partial_file_keeps_the_other_defaults() {
        let p: Preferences = serde_json::from_str(r#"{ "dj": { "vinylSync": "locked" } }"#).unwrap();
        assert_eq!(p.dj.vinyl_sync, VinylSync::Locked);
        assert!(p.dj.quantize);
        assert!(p.dj.auto_gain);
        assert_eq!(p.dj.pitch_range, 0.08);
        assert_eq!(p.audio, AudioSettings::default());
        assert_eq!(p.ui, UiPreferences::default(), "a file from before the interface kept its own");
        assert!(p.library.pause_while_playing);
        assert!(!p.library.import_offered);
        assert!(p.library.folders.is_empty());
        assert!(!p.library.folders_seeded);
        assert_eq!(p.library.separate_on_load, None);
        assert_eq!(p.auto_dj, AutoDjPreferences { fade_beats: 16, fade_s: 10.0 });
        assert!(!p.dj.cue_on_load, "the headphones stay where they are at a load");
        assert!(!p.dj.protect_playing, "a load onto a deck that plays is asked about");
        assert!(p.keys.is_empty(), "every action keeps the keys Prisme gives it");
    }

    #[test]
    fn a_card_set_up_is_found_again_by_its_model_the_last_setup_kept() {
        use crate::dto::DeviceChoice;
        use prisme_audio_io::Backend;
        let usb = |input: &str| AudioSettings {
            backend: Backend::Usb,
            input: Some(DeviceChoice { id: "usb:1397:0509".into(), name: input.into() }),
            simulate: true,
            ..AudioSettings::default()
        };
        let mut p = Preferences::default();
        p.remember_setup("UMC404HD 192k", &usb("first"));
        p.remember_setup("Speakers (2- Realtek Audio)", &AudioSettings::default());
        p.remember_setup("UMC404HD 192k", &usb("second"));
        assert_eq!(p.audio_setups.len(), 2, "one setup a card");
        assert_eq!(p.audio_setups[0].card, "umc404hd 192k", "the last set up first");
        let found = p.setup_of("USB Audio (UMC404HD 192k)").expect("the card under another name");
        assert_eq!(found.input.as_ref().map(|i| i.name.as_str()), Some("second"));
        assert!(!found.simulate, "a simulated turntable is no part of a setup");
        assert!(p.setup_of("Speakers (Realtek Audio)").is_some(), "plugged into another port");
        assert!(p.setup_of("SL3").is_none());
        assert!(p.setup_of("").is_none(), "no name is no card");
        for n in 0..SETUPS_KEPT + 2 {
            p.remember_setup(&format!("Card {n}"), &AudioSettings::default());
        }
        assert_eq!(p.audio_setups.len(), SETUPS_KEPT, "the oldest forgotten");
    }

    #[test]
    fn a_driver_of_its_own_is_found_by_its_card() {
        use prisme_audio_io::Backend;
        let asio = AudioSettings { backend: Backend::Asio, ..AudioSettings::default() };
        let mut p = Preferences::default();
        p.remember_setup("UMC ASIO Driver", &asio);
        p.remember_setup("Focusrite USB ASIO", &AudioSettings::default());
        assert_eq!(p.setup_of("UMC404HD 192k"), Some(&asio), "the card of the driver");
        assert_eq!(p.setup_of("Scarlett 2i2 USB"), None, "the words of every driver tell nothing");
        assert_eq!(p.setup_of("Focusrite Scarlett"), None, "a shared word, but no driver of its own");
    }

    #[test]
    fn a_fade_length_out_of_reach_is_brought_back() {
        let bounded = AutoDjPreferences { fade_beats: 0, fade_s: f64::NAN }.bounded();
        assert_eq!(bounded, AutoDjPreferences { fade_beats: 1, fade_s: 10.0 });
        let long = AutoDjPreferences { fade_beats: 1000, fade_s: 600.0 }.bounded();
        assert_eq!(long, AutoDjPreferences { fade_beats: 128, fade_s: 60.0 });
    }

    #[test]
    fn a_file_from_before_the_live_inputs_reads_them_off() {
        let p: Preferences = serde_json::from_str(r#"{ "mixer": { "limiter": false } }"#).unwrap();
        assert!(!p.mixer.limiter);
        assert_eq!((p.mixer.balance, p.mixer.booth, p.mixer.booth_gain), (0.0, None, 1.0));
        assert_eq!(p.mixer.mic, LivePreferences::default());
        assert!(!p.mixer.talkover);
        assert!(!p.mixer.split_cue, "the headphones blend unless split");
        assert!(!p.mixer.crossfader_reverse);
        assert_eq!(p.mixer.talkover_depth_db, -18.0);
        assert_eq!(p.mixer.record_source, None, "nothing recorded yet");
    }

    #[test]
    fn separating_on_load_stays_off_where_it_was_chosen_and_open_where_it_was_the_default() {
        let saved = |json: &str| {
            let mut p: Preferences = serde_json::from_str(json).unwrap();
            p.library.settle();
            p.library.separate_on_load
        };
        assert_eq!(saved(r#"{ "library": { "separateOnLoad": true } }"#), None);
        assert_eq!(saved(r#"{ "library": { "separateOnLoad": false } }"#), Some(false));
        assert_eq!(saved(r#"{ "library": { "separateOnLoad": false, "stemsOnLoad": true } }"#), Some(true));
        assert_eq!(saved(r#"{ "library": { "stemsOnLoad": true } }"#), Some(true));
        // what is saved from now on holds the choice alone
        let mut p: Preferences =
            serde_json::from_str(r#"{ "library": { "separateOnLoad": false } }"#).unwrap();
        assert!(p.library.settle());
        assert!(!p.library.settle());
        let json = serde_json::to_string(&p).unwrap();
        assert!(json.contains(r#""stemsOnLoad":false"#) && !json.contains("separateOnLoad"));
    }

    #[test]
    fn the_one_record_of_a_file_from_before_each_turntable_had_its_own_goes_to_every_turntable() {
        let mut p: Preferences = serde_json::from_str(
            r#"{ "audio": { "timecodeFormat": "serato_cd" }, "decks": [{}, { "timecode": "serato_cv02_b" }] }"#,
        )
        .unwrap();
        assert!(p.settle());
        assert_eq!(
            p.decks.each_ref().map(|d| d.timecode_format().id),
            ["serato_cd", "serato_cv02_b", "serato_cd", "serato_cd"]
        );
        assert!(!serde_json::to_string(&p).unwrap().contains("timecodeFormat"));
        assert!(!p.settle());
    }

    #[test]
    fn a_turntable_without_a_record_or_with_one_unknown_reads_the_first_one() {
        let mut p: Preferences =
            serde_json::from_str(r#"{ "decks": [{}, { "timecode": "a_record_of_later" }] }"#).unwrap();
        assert!(!p.settle());
        assert_eq!(p.decks[0].timecode, None);
        assert_eq!([0, 1].map(|d| p.decks[d].timecode_format().id), ["serato_cv02_a"; 2]);
    }

    #[test]
    fn the_settings_of_a_removed_feature_are_ignored() {
        let p: Preferences =
            serde_json::from_str(r#"{ "ui": { "phoneTouch": true, "startFullscreen": true } }"#).unwrap();
        assert!(p.ui.start_fullscreen);
    }

    #[test]
    fn the_screen_of_the_decks_and_what_it_shows_are_kept() {
        let none: Preferences = serde_json::from_str("{}").unwrap();
        assert_eq!((none.ui.decks_screen, none.ui.decks_content), (None, DecksContent::WavesAndDecks));
        let p: Preferences =
            serde_json::from_str(r#"{ "ui": { "decksScreen": "DISPLAY2", "decksContent": "waves" } }"#)
                .unwrap();
        assert_eq!(p.ui.decks_screen.as_deref(), Some("DISPLAY2"));
        assert_eq!(p.ui.decks_content, DecksContent::Waves);
        let kept: Preferences = serde_json::from_str(&serde_json::to_string(&p).unwrap()).unwrap();
        assert_eq!(kept.ui, p.ui);
    }

    #[test]
    fn a_file_from_before_four_decks_keeps_its_two() {
        let p: Preferences =
            serde_json::from_str(r#"{ "decks": [{ "keyLock": true }, { "rpm": "45" }] }"#).unwrap();
        assert!(p.decks[0].key_lock);
        assert_eq!(p.decks[1].rpm, Rpm::Rpm45);
        assert_eq!(p.decks[2], DeckPreferences::default());
        assert!(!p.decks[0].fader_start, "fader start is off unless chosen");
        assert_eq!(p.decks[0].pitch_range, None);
        assert_eq!((p.decks[0].sampler_level(), p.decks[0].size()), (1.0, 4.0), "as before they were kept");
    }

    #[test]
    fn a_size_or_a_sampler_level_out_of_reach_reads_as_the_default() {
        let p: Preferences = serde_json::from_str(
            r#"{ "decks": [{ "sizeBeats": 0, "samplerGain": -1 }, { "sizeBeats": 0.0625, "samplerGain": 0 }] }"#,
        )
        .unwrap();
        assert_eq!((p.decks[0].size(), p.decks[0].sampler_level()), (4.0, 1.0));
        assert_eq!((p.decks[1].size(), p.decks[1].sampler_level()), (0.0625, 0.0));
    }

    #[test]
    fn a_file_from_before_the_ranges_of_the_decks_gives_them_all_the_general_one() {
        let p: Preferences =
            serde_json::from_str(r#"{ "dj": { "pitchRange": 0.16 }, "decks": [{ "pitchRange": 0.5 }] }"#)
                .unwrap();
        assert_eq!(p.tempo_range(0), 0.5);
        assert_eq!([1, 2, 3].map(|deck| p.tempo_range(deck)), [0.16; 3]);
        assert_eq!(p.dj.decks(), 2);
    }

    #[test]
    fn two_decks_or_four_are_saved_as_their_number() {
        let read = |json: &str| serde_json::from_str::<DjPreferences>(json).map(|p| p.deck_count).ok();
        assert_eq!(read(r#"{ "deckCount": 4 }"#), Some(DeckCount::Four));
        assert_eq!(read(r#"{ "deckCount": 2 }"#), Some(DeckCount::Two));
        assert_eq!(read(r#"{ "deckCount": 3 }"#), None);
        assert_eq!(read("{}"), Some(DeckCount::Two));
        let four = DjPreferences { deck_count: DeckCount::Four, ..Default::default() };
        assert!(serde_json::to_string(&four).unwrap().contains(r#""deckCount":4"#));
        assert_eq!(four.decks(), 4);
    }

    #[test]
    fn the_keys_of_the_dj_read_with_the_modifiers_they_hold() {
        let p: Preferences = serde_json::from_str(
            r#"{ "keys": { "deck3.play": [{ "code": "KeyG", "shift": true }], "general.help": [] } }"#,
        )
        .unwrap();
        assert_eq!(p.keys["deck3.play"], [KeyPreference { code: "KeyG".into(), ctrl: false, shift: true }]);
        assert!(p.keys["general.help"].is_empty());
        let json = serde_json::to_string(&p.keys).unwrap();
        assert_eq!(json, r#"{"deck3.play":[{"code":"KeyG","shift":true}],"general.help":[]}"#);
    }

    #[test]
    fn preferences_survive_a_round_trip() {
        let mut p = Preferences::default();
        p.decks[1] = DeckPreferences {
            vinyl_enabled: true,
            vinyl_mode: VinylMode::Relative,
            rpm: Rpm::Rpm45,
            lead_in_s: Some(2.5),
            swap_channels: true,
            timecode: Some("serato_cd".into()),
            key_lock: true,
            fader_start: true,
            pitch_range: Some(0.5),
            samples: vec![Some("C:/Samples/horn.wav".into()), None],
            sampler_gain: 0.5,
            size_beats: 0.25,
        };
        p.library.folders = vec!["E:/".into(), "D:/Sets".into()];
        p.library.folders_seeded = true;
        p.library.last_folder = Some("C:/Music/House".into());
        p.mixer.booth = Some(4);
        p.auto_dj = AutoDjPreferences { fade_beats: 32, fade_s: 15.0 };
        p.mixer.split_cue = true;
        p.mixer.record_source = Some(RecordSource::Input { first: 4 });
        p.mixer.crossfader_reverse = true;
        p.mixer.mic = LivePreferences { input: Some(InputChannels { first: 4, stereo: false }), level: 0.5 };
        p.keys = BTreeMap::from([
            ("deck1.play".into(), vec![KeyPreference { code: "KeyG".into(), ctrl: true, shift: false }]),
            ("library.search".into(), Vec::new()),
        ]);
        let json = serde_json::to_string(&p).unwrap();
        assert_eq!(serde_json::from_str::<Preferences>(&json).unwrap(), p);
    }
}

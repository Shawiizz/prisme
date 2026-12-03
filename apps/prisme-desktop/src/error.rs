//! Errors returned to the frontend, as they are: each sent by its code with what the interface
//! needs to word it in its language (`errors.ts`), decks and hot cues counted from 0. Those it
//! does not word carry their English message.

use prisme_actions::switch::LiveSource;
use prisme_audio_io::latency::LatencyError;
use prisme_audio_io::AudioError;
use prisme_audio_io::Backend;
use prisme_media::MediaError;
use serde::ser::SerializeMap;
use serde::{Serialize, Serializer};
use std::fmt::Display;

#[derive(Debug, thiserror::Error, Serialize)]
#[serde(tag = "code", rename_all = "camelCase")]
#[cfg_attr(test, derive(ts_rs::TS), ts(rename = "BackendError"))]
pub enum AppError {
    #[error("audio is not running")]
    AudioNotRunning,
    #[error("the separation model is not installed")]
    NoStemsModel,
    #[error("invalid deck {deck}")]
    InvalidDeck { deck: usize },
    #[error("no track on deck {}", .deck + 1)]
    NoTrack { deck: usize },
    #[error("a crate needs a name")]
    EmptyCrateName,
    #[error("a chain of effects saved needs a name")]
    EmptyFxChainName,
    #[error("no chain of effects saved as {id}")]
    NoSavedFxChain { id: u32 },
    #[error("a smart crate picks its own tracks")]
    SmartCrate,
    /// No list is pinned over the list shown for tracks to go to.
    #[error("no list is pinned")]
    NoListPinned,
    /// The list pinned holds no track for others to follow.
    #[error("the list pinned is empty")]
    EmptySet,
    #[error("a smart crate needs a rule")]
    NoRule,
    /// A rule of a smart crate bounding the years by other than whole years.
    #[error("rule {}: a year is a whole number", .rule + 1)]
    RuleYear { rule: usize },
    /// A rule of a smart crate naming a key the Camelot wheel does not have.
    #[error("rule {}: {key} is not a key of the Camelot wheel", .rule + 1)]
    RuleKey { rule: usize, key: String },
    #[error("deck {} has no beat grid", .deck + 1)]
    NoBeatGrid { deck: usize },
    #[error("{bpm} BPM is out of range")]
    InvalidBpm { bpm: f64 },
    /// A pin the grid of the deck's track cannot take: the tempo out of reach beside it.
    #[error("deck {}: no beat can be pinned there", .deck + 1)]
    PinRefused { deck: usize },
    #[error("unknown key {key}")]
    InvalidKey { key: String },
    #[error("a sampler sound lasts {seconds} s at most: load longer files on a deck")]
    SampleTooLong { seconds: f64 },
    #[error("already recording")]
    AlreadyRecording,
    #[error("your own mixer mixes: the master of Prisme plays nothing to record")]
    SilentMaster,
    #[error("no headphones of their own to preview in: choose their outputs in the settings")]
    NoPreviewOutput,
    #[error("nothing to record without asking: choose the inputs of your mixer in the Rec menu")]
    NoRecordSource,
    /// An input of a live source chosen for the other.
    #[error("the {live:?} source has one of these inputs")]
    InputTaken { live: LiveSource },
    /// The track of a deck that plays stays on it, the DJ having chosen so (`eject`: taken off,
    /// else replaced).
    #[error("deck {} plays: its track stays on it", .deck + 1)]
    DeckPlays { deck: usize, eject: bool },
    /// The track of a deck that plays leaves it once the DJ says so: `target` performed again
    /// then, taking `track` of the library if it took one.
    #[error("deck {} plays: its track leaves it once the DJ says so", .deck + 1)]
    ConfirmReplace { target: String, deck: usize, eject: bool, track: Option<String> },
    /// A deck put on its record or its input while the driver in use has the turntables off:
    /// they are turned on once the DJ says so, `target` performed again then (if an action
    /// asked).
    #[error("the turntables are off for the {driver} driver: deck {} hears nothing", .deck + 1)]
    ConfirmTurntables { deck: usize, driver: Backend, target: Option<String> },
    /// An action of a deck its record holds in place (ABS): it would move the track, or start
    /// or stop it.
    #[error("the record holds deck {} in ABS", .deck + 1)]
    RecordHolds { deck: usize },
    #[error("the {driver} driver has no input for the turntables")]
    NoTurntableInput { driver: Backend },
    #[error("{folder} is not a folder")]
    FolderNotFound { folder: String },
    /// The music folder it is, or is in.
    #[error("already in the music folder {folder}")]
    FolderAlreadyIn { folder: String },
    /// The music folder it holds.
    #[error("holds the music folder {folder}")]
    FolderHoldsAnother { folder: String },
    #[error("no folder is added on iOS")]
    FoldersFixed,
    #[error("the main music folder stays: choose another one instead")]
    MainFolderStays,
    /// The files whose genre could not be written.
    #[error("{}", genre_not_written(.files))]
    GenreNotWritten { files: Vec<String> },
    #[error("controller {controller} is not plugged in")]
    ControllerUnplugged { controller: String },
    #[error("unknown timecode format {format}")]
    UnknownFormat { format: String },
    #[error("the engine is busy, try again")]
    EngineBusy,
    #[error("allow Prisme to listen to the inputs of the sound card, then apply again")]
    InputsNotAllowed,
    #[error("the file downloaded is not the new version of Prisme")]
    #[cfg_attr(not(target_os = "android"), allow(dead_code))]
    NotTheUpdate,
    #[error("a deck plays: the new version installs once they are all stopped")]
    DecksPlay,
    #[error("no audio output device found")]
    NoOutputDevice,
    #[error("audio device not found: {device}")]
    DeviceNotFound { device: String },
    #[error("{backend} is not available on this computer")]
    BackendUnavailable { backend: Backend },
    #[error("the input runs at {input} Hz but the output at {output} Hz; set both devices to the same rate")]
    SampleRateMismatch { input: u32, output: u32 },
    #[error("USB card: {card} waits to be allowed")]
    UsbAsked { card: String },
    #[error("USB card: {card} was not allowed")]
    UsbRefused { card: String },
    #[error("{device} is held by another application")]
    DeviceHeld { device: String },
    #[error("Windows does not let applications hold {device} alone")]
    ExclusiveRefused { device: String },
    #[error("no click came back from output {output} to input {input}: is the cable there?")]
    NoClick { output: usize, input: usize },
    #[error("cannot open {path}")]
    CannotOpen { path: String },
    #[error("{error}")]
    UnreadableFile {
        #[serde(skip)]
        error: MediaError,
    },
    #[error(transparent)]
    Library(
        #[from]
        #[serde(serialize_with = "message")]
        #[cfg_attr(test, ts(type = "{ message: string }"))]
        prisme_library::DbError,
    ),
    #[error(transparent)]
    Rekordbox(
        #[from]
        #[serde(serialize_with = "message")]
        #[cfg_attr(test, ts(type = "{ message: string }"))]
        prisme_import::rekordbox::RekordboxError,
    ),
    #[error("MIDI: {0}")]
    Midi(
        #[serde(serialize_with = "message")]
        #[cfg_attr(test, ts(type = "{ message: string }"))]
        String,
    ),
    #[error("HID: {0}")]
    Hid(
        #[serde(serialize_with = "message")]
        #[cfg_attr(test, ts(type = "{ message: string }"))]
        String,
    ),
    #[error(transparent)]
    Media(
        #[serde(serialize_with = "message")]
        #[cfg_attr(test, ts(type = "{ message: string }"))]
        MediaError,
    ),
    #[error(transparent)]
    Audio(
        #[serde(serialize_with = "message")]
        #[cfg_attr(test, ts(type = "{ message: string }"))]
        AudioError,
    ),
    #[error(transparent)]
    Io(
        #[from]
        #[serde(serialize_with = "message")]
        #[cfg_attr(test, ts(type = "{ message: string }"))]
        std::io::Error,
    ),
    /// An action asked of the one that does not perform it (the interface's, or one only shown).
    #[error("{0} is not performed here")]
    NotPerformed(
        #[serde(serialize_with = "message")]
        #[cfg_attr(test, ts(type = "{ message: string }"))]
        String,
    ),
    #[error("{0}")]
    Other(
        #[serde(serialize_with = "message")]
        #[cfg_attr(test, ts(type = "{ message: string }"))]
        String,
    ),
}

fn genre_not_written(files: &[String]) -> String {
    match files {
        [one] => format!("genre not written into {one}"),
        many => format!("genre not written into {} files", many.len()),
    }
}

/// An error the interface does not word, as its message.
fn message<S: Serializer>(error: &impl Display, s: S) -> Result<S::Ok, S::Error> {
    let mut map = s.serialize_map(Some(1))?;
    map.serialize_entry("message", &error.to_string())?;
    map.end()
}

impl AppError {
    /// Whether another application holds the sound card.
    pub fn device_busy(&self) -> bool {
        match self {
            AppError::Audio(e) => e.device_busy(),
            AppError::DeviceHeld { .. } => true,
            _ => false,
        }
    }
}

/// The audio's errors the interface words, as its own.
impl From<AudioError> for AppError {
    fn from(e: AudioError) -> Self {
        match e {
            AudioError::NoOutputDevice => AppError::NoOutputDevice,
            AudioError::DeviceNotFound(device) => AppError::DeviceNotFound { device },
            AudioError::BackendUnavailable(backend) => AppError::BackendUnavailable { backend },
            AudioError::SampleRateMismatch { input, output } => {
                AppError::SampleRateMismatch { input, output }
            }
            AudioError::UsbAsked(card) => AppError::UsbAsked { card },
            AudioError::UsbRefused(card) => AppError::UsbRefused { card },
            AudioError::DeviceHeld(device) => AppError::DeviceHeld { device },
            AudioError::ExclusiveRefused(device) => AppError::ExclusiveRefused { device },
            e => AppError::Audio(e),
        }
    }
}

impl From<LatencyError> for AppError {
    fn from(e: LatencyError) -> Self {
        match e {
            LatencyError::Audio(e) => e.into(),
            LatencyError::NoClick { output, input } => AppError::NoClick { output, input },
        }
    }
}

impl From<MediaError> for AppError {
    fn from(e: MediaError) -> Self {
        match e {
            MediaError::Open { path, .. } => AppError::CannotOpen { path },
            MediaError::Format(_) | MediaError::NoAudio | MediaError::NoSampleRate => {
                AppError::UnreadableFile { error: e }
            }
            e => AppError::Media(e),
        }
    }
}

/// An error as it was sent, kept to be sent again.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ErrorDto(serde_json::Value);

impl From<&AppError> for ErrorDto {
    fn from(e: &AppError) -> Self {
        Self(serde_json::to_value(e).unwrap_or_default())
    }
}

pub type AppResult<T> = Result<T, AppError>;

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn sent(e: AppError) -> serde_json::Value {
        serde_json::to_value(e).unwrap()
    }

    #[test]
    fn an_error_reaches_the_interface_with_its_code_and_what_words_it() {
        assert_eq!(sent(AppError::NoTrack { deck: 1 }), json!({ "code": "noTrack", "deck": 1 }));
        assert_eq!(sent(AppError::EngineBusy), json!({ "code": "engineBusy" }));
        assert_eq!(
            sent(AudioError::DeviceNotFound("UMC404HD".into()).into()),
            json!({ "code": "deviceNotFound", "device": "UMC404HD" })
        );
        assert_eq!(
            sent(LatencyError::Audio(AudioError::UsbRefused("UMC404HD 192k".into())).into()),
            json!({ "code": "usbRefused", "card": "UMC404HD 192k" })
        );
    }

    #[test]
    fn an_error_the_interface_does_not_word_carries_its_message() {
        assert_eq!(sent(AppError::Other("lost".into())), json!({ "code": "other", "message": "lost" }));
        assert_eq!(sent(AppError::Midi("busy".into())), json!({ "code": "midi", "message": "busy" }));
        let unreadable = AppError::from(MediaError::NoAudio);
        assert_eq!(sent(unreadable), json!({ "code": "unreadableFile" }));
    }

    #[test]
    fn a_genre_not_written_says_into_what() {
        let one = AppError::GenreNotWritten { files: vec!["a.mp3".into()] };
        assert_eq!(one.to_string(), "genre not written into a.mp3");
        let two = AppError::GenreNotWritten { files: vec!["a.mp3".into(), "b.flac".into()] };
        assert_eq!(sent(two), json!({ "code": "genreNotWritten", "files": ["a.mp3", "b.flac"] }));
    }
}

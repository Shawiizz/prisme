//! Recording the mix to a FLAC or WAV file (24-bit, see [`file`]), with its tracklist from the
//! history of the set, as text and as a CUE sheet next to it: the tracks already heard when it
//! started at its very start, then each one from when it was first heard.
//!
//! The engine queues what it records; a writer thread empties the queue to the file and
//! stops when asked or when the engine is gone (audio restarted). A crash loses a second at
//! most; a set longer than a WAV file holds (4 GB: 4 hours at 48 kHz) goes on in `… 2.wav`,
//! `… 3.wav`. However it ends (stopped, the audio lost, the app closed), the interface is told
//! where it went (`recording-saved`).

mod file;

use crate::dto::{RecordingDto, RecordingFailureDto};
use crate::error::{AppError, AppResult};
use crate::preferences::RecordFormat;
use crate::state::{lock, AppState};
use file::AudioFile;
use prisme_engine::{Command, RecordSource};
use prisme_library::{HistoryPlay, LibraryDb};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};
use tracing::{error, warn};

pub const SAVED_EVENT: &str = "recording-saved";

/// What the queue holds if the writer stalls (seconds).
const QUEUE_S: usize = 4;
const IDLE: Duration = Duration::from_millis(20);
/// `2026-10-11 21h30m05`: sorts by date, valid in a file name.
const FILE_TIME: &str = "%Y-%m-%d %Hh%Mm%S";
/// How often what was written is made safe on the disk.
const FLUSH_EVERY: Duration = Duration::from_secs(1);

pub struct Recorder {
    app: AppHandle,
    /// The first file: the others are named after it.
    path: PathBuf,
    source: RecordSource,
    format: RecordFormat,
    started_at_ms: i64,
    stop: Arc<AtomicBool>,
    /// The writer of the current audio session.
    writer: Option<JoinHandle<Written>>,
    /// Seconds the writers that ended wrote.
    earlier_s: f64,
    /// Why the audio was not written whole, if it was not.
    failure: Option<RecordingFailureDto>,
    /// The last file written in, by its number (1: the first).
    part: Arc<AtomicUsize>,
    /// Where the plays of the tracklist are read.
    db: Arc<LibraryDb>,
    /// The tracks heard when the recording started (deck, path): they open the tracklist.
    heard_at_start: Vec<(usize, PathBuf)>,
}

/// What a writer wrote, and why it stopped early if it did.
struct Written {
    seconds: f64,
    failure: Option<std::io::Error>,
}

impl Recorder {
    /// Starts recording `source` into a new file of the DJ's format in `folder`, named after the
    /// local time.
    pub fn start(
        app: AppHandle,
        state: &AppState,
        source: RecordSource,
        folder: &Path,
        db: Arc<LibraryDb>,
    ) -> AppResult<Self> {
        std::fs::create_dir_all(folder)?;
        let format = state.preferences.read(|p| p.dj.record_format);
        let name = format!("Prisme {}.{}", chrono::Local::now().format(FILE_TIME), format.extension());
        let path = folder.join(name);
        let (stop, part) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicUsize::new(1)));
        let writer = begin(state, source, format, &path, &part, &stop)?;
        let started_at_ms = prisme_library::now_ms();
        let heard_at_start = crate::history::deck_states(state)
            .into_iter()
            .filter(|&(_, load, _, heard)| load.is_some() && heard)
            .map(|(deck, _, path, _)| (deck, path))
            .collect();
        Ok(Self {
            app,
            path,
            source,
            format,
            started_at_ms,
            stop,
            writer: Some(writer),
            earlier_s: 0.0,
            failure: None,
            part,
            db,
            heard_at_start,
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Goes on recording from a new audio session, the old one gone with its engine: in the
    /// next file, at the new session's rate.
    pub fn resume(&mut self, state: &AppState) -> AppResult<()> {
        if let Some(ended) = self.writer.take() {
            // the old engine is gone: its writer ends once it has written what it queued
            self.ended(ended);
        }
        self.part.fetch_add(1, Ordering::AcqRel);
        match begin(state, self.source, self.format, &self.path, &self.part, &self.stop) {
            Ok(writer) => {
                self.writer = Some(writer);
                Ok(())
            }
            Err(e) => {
                self.part.fetch_sub(1, Ordering::AcqRel);
                Err(e)
            }
        }
    }

    /// Counts what a writer that ended wrote, and why it stopped early if it did.
    fn ended(&mut self, writer: JoinHandle<Written>) {
        let failure = match writer.join() {
            Ok(written) => {
                self.earlier_s += written.seconds;
                written.failure.map(|e| {
                    warn!("recording cut short: {e}");
                    match e.kind() {
                        std::io::ErrorKind::StorageFull => RecordingFailureDto::DiskFull,
                        _ => RecordingFailureDto::NotWritten,
                    }
                })
            }
            Err(_) => {
                warn!("recording cut short: the recording thread failed");
                Some(RecordingFailureDto::Stopped)
            }
        };
        if let Some(failure) = failure {
            self.failure.get_or_insert(failure);
        }
    }

    /// Ends the file and writes the tracklist of what was played since the start, then tells
    /// the interface what was saved, and what was not.
    pub fn stop(mut self, state: &AppState) -> RecordingDto {
        match state.send(Command::StopRecording) {
            Ok(()) | Err(AppError::AudioNotRunning) => {}
            // the writer stops all the same, the engine's queue left unread
            Err(e) => warn!("the engine was not told to stop recording: {e}"),
        }
        self.stop.store(true, Ordering::Release);
        if let Some(writer) = self.writer.take() {
            self.ended(writer);
        }
        let parts = self.part.load(Ordering::Acquire);
        let (tracks, tracklist) = match self.write_tracklist(parts) {
            Ok((tracks, tracklist)) => (tracks, Some(tracklist)),
            Err(e) => {
                error!("tracklist of {} not written: {e}", self.path.display());
                (0, None)
            }
        };
        let saved = RecordingDto {
            seconds: self.earlier_s,
            tracks,
            failure: self.failure.take(),
            ..RecordingDto::of(&self.path, parts, tracklist.as_deref())
        };
        *lock(&state.recorded) = Some(saved.clone());
        let _ = self.app.emit(SAVED_EVENT, &saved);
        saved
    }

    /// Writes the tracklist beside the recording of `parts` files: how many tracks it holds,
    /// and where it went.
    fn write_tracklist(&self, parts: usize) -> AppResult<(usize, PathBuf)> {
        let mut plays = Vec::new();
        for (deck, path) in &self.heard_at_start {
            plays.extend(self.db.play_before(path, *deck, self.started_at_ms)?);
        }
        plays.extend(self.db.plays_since(self.started_at_ms)?);
        plays.sort_by_key(|p| p.played_at_ms);
        let text = self.path.with_extension("txt");
        std::fs::write(&text, tracklist_text(&plays, self.started_at_ms))?;
        // a sheet holds the tracks of one file
        if parts == 1 {
            let file_name =
                self.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            std::fs::write(
                self.path.with_extension("cue"),
                cue_sheet(&plays, self.started_at_ms, &file_name),
            )?;
        }
        Ok((plays.len(), text))
    }
}

/// Has the engine queue `source` to a writer of the recording at `first`, in `format`, from file
/// `part`.
fn begin(
    state: &AppState,
    source: RecordSource,
    format: RecordFormat,
    first: &Path,
    part: &Arc<AtomicUsize>,
    stop: &Arc<AtomicBool>,
) -> AppResult<JoinHandle<Written>> {
    let sample_rate = state.sample_rate().ok_or(AppError::AudioNotRunning)?;
    let path = part_path(first, part.load(Ordering::Acquire));
    let file = AudioFile::create(&path, format, sample_rate)?;
    let (sink, queue) = rtrb::RingBuffer::new(sample_rate as usize * 2 * QUEUE_S);
    if let Err(e) = state.send(Command::StartRecording { source, sink }) {
        drop(file);
        let _ = std::fs::remove_file(&path);
        return Err(e);
    }
    let (stop, part, first) = (stop.clone(), part.clone(), first.to_owned());
    let files = Files { first, part, format, sample_rate, samples_per_file: format.samples_per_file() };
    Ok(std::thread::Builder::new()
        .name("prisme-recording".into())
        .spawn(move || write(queue, file, &stop, &files))
        .expect("cannot start the recording thread"))
}

/// The files of a recording: the first, the number of the one written in, their format and rate,
/// the samples each takes if it has an end.
struct Files {
    first: PathBuf,
    part: Arc<AtomicUsize>,
    format: RecordFormat,
    sample_rate: u32,
    samples_per_file: Option<u64>,
}

/// Writes what the engine queues to `file` (the one numbered in `files`) until stopped or the
/// engine is gone: safe on the disk every second, the next part in a file of its own once one is
/// full. The seconds written, and why it stopped early if it did (a disk full, a drive gone).
fn write(queue: rtrb::Consumer<f32>, file: AudioFile, stop: &AtomicBool, files: &Files) -> Written {
    let mut samples = 0;
    let failure = write_samples(queue, file, stop, files, &mut samples).err();
    let frames = samples / u64::from(AudioFile::CHANNELS);
    Written { seconds: frames as f64 / f64::from(files.sample_rate), failure }
}

/// [`write`], counting the `samples` written.
fn write_samples(
    mut queue: rtrb::Consumer<f32>,
    mut file: AudioFile,
    stop: &AtomicBool,
    files: &Files,
    samples: &mut u64,
) -> std::io::Result<()> {
    let mut in_file = 0u64;
    let mut flushed = Instant::now();
    loop {
        let available = queue.slots();
        if available == 0 {
            if stop.load(Ordering::Acquire) || queue.is_abandoned() {
                break;
            }
            std::thread::sleep(IDLE);
            continue;
        }
        let chunk = queue.read_chunk(available).expect("slots were counted");
        // the chunk's iterator frees the slots as it reads them
        for sample in chunk {
            // a file ends on a whole frame
            if Some(in_file) == files.samples_per_file {
                let next = files.part.fetch_add(1, Ordering::AcqRel) + 1;
                let next =
                    AudioFile::create(&part_path(&files.first, next), files.format, files.sample_rate)?;
                std::mem::replace(&mut file, next).finalize()?;
                in_file = 0;
            }
            file.write(sample)?;
            in_file += 1;
            *samples += 1;
        }
        if flushed.elapsed() >= FLUSH_EVERY {
            file.flush()?;
            flushed = Instant::now();
        }
    }
    file.finalize()
}

/// The file of part `part` of the recording at `first`: `first` itself, then `… 2.wav`.
fn part_path(first: &Path, part: usize) -> PathBuf {
    if part == 1 {
        return first.to_owned();
    }
    let stem = first.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let extension = first.extension().map(|e| e.to_string_lossy().into_owned()).unwrap_or_default();
    first.with_file_name(format!("{stem} {part}.{extension}"))
}

/// "Artist - Title", or the file name without its extension.
fn track_name(play: &HistoryPlay) -> (Option<String>, String) {
    let tags = play.record.as_ref().map(|r| &r.tags);
    let title = tags.and_then(|t| t.title.clone()).unwrap_or_else(|| {
        Path::new(&play.path)
            .file_stem()
            .map_or_else(|| play.path.clone(), |s| s.to_string_lossy().into_owned())
    });
    (tags.and_then(|t| t.artist.clone()), title)
}

fn offset_ms(play: &HistoryPlay, started_at_ms: i64) -> i64 {
    (play.played_at_ms - started_at_ms).max(0)
}

/// One line per track: `h:mm:ss Artist - Title`.
fn tracklist_text(plays: &[HistoryPlay], started_at_ms: i64) -> String {
    let mut text = String::new();
    for play in plays {
        let s = offset_ms(play, started_at_ms) / 1000;
        let (artist, title) = track_name(play);
        let name = match artist {
            Some(artist) => format!("{artist} - {title}"),
            None => title,
        };
        let _ = writeln!(text, "{}:{:02}:{:02} {name}", s / 3600, s / 60 % 60, s % 60);
    }
    text
}

/// A CUE sheet: players split the recording into its tracks with it.
fn cue_sheet(plays: &[HistoryPlay], started_at_ms: i64, file_name: &str) -> String {
    let quoted = |s: &str| s.replace('"', "'");
    let title = Path::new(file_name).file_stem().map_or(file_name.into(), |s| s.to_string_lossy());
    // WAVE: any file of audio samples, FLAC too, as players read it
    let mut cue = format!("TITLE \"{}\"\nFILE \"{}\" WAVE\n", quoted(&title), quoted(file_name));
    for (i, play) in plays.iter().enumerate() {
        let (artist, title) = track_name(play);
        // CUE positions are minutes:seconds:frames, 75 frames a second
        let frames = offset_ms(play, started_at_ms) * 75 / 1000;
        let _ = write!(cue, "  TRACK {:02} AUDIO\n    TITLE \"{}\"\n", i + 1, quoted(&title));
        if let Some(artist) = artist {
            let _ = writeln!(cue, "    PERFORMER \"{}\"", quoted(&artist));
        }
        let _ =
            writeln!(cue, "    INDEX 01 {:02}:{:02}:{:02}", frames / 75 / 60, frames / 75 % 60, frames % 75);
    }
    cue
}

#[cfg(test)]
mod tests {
    use super::*;
    use prisme_library::{FileStamp, TrackRecord};
    use prisme_media::TrackTags;

    fn plays() -> Vec<HistoryPlay> {
        let tags = TrackTags {
            title: Some("Strobe".into()),
            artist: Some("deadmau5".into()),
            ..TrackTags::default()
        };
        let analysis = prisme_analysis::TrackAnalysis::default();
        let record = TrackRecord::analyzed(
            Path::new("C:/Music/s.mp3"),
            FileStamp { size: 1, modified_ms: 1 },
            1.0,
            analysis,
            tags,
        );
        vec![
            HistoryPlay { path: record.path.clone(), deck: 0, played_at_ms: 1_000, record: Some(record) },
            HistoryPlay {
                path: "C:/Music/Untitled \"live\".mp3".into(),
                deck: 1,
                played_at_ms: 3_726_500,
                record: None,
            },
        ]
    }

    #[test]
    fn a_recording_ended_names_its_file_its_folder_and_its_tracklist() {
        let first = Path::new("C:/Users/dj/Documents/Prisme Recordings/Prisme 21h30.wav");
        let saved = RecordingDto::of(first, 2, Some(&first.with_extension("txt")));
        assert_eq!(
            (saved.file_name.as_str(), saved.folder.as_str(), saved.tracklist.as_deref(), saved.parts),
            ("Prisme 21h30.wav", "C:/Users/dj/Documents/Prisme Recordings", Some("Prisme 21h30.txt"), 2)
        );
        assert_eq!(RecordingDto::of(first, 1, None).tracklist, None);
    }

    #[test]
    fn a_recording_goes_on_in_a_new_file_when_one_is_full() {
        let dir = std::env::temp_dir().join(format!("prisme-recording-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let first = dir.join("set.wav");
        let (mut sink, queue) = rtrb::RingBuffer::new(64);
        for i in 0..20 {
            sink.push(i as f32 / 100.0).unwrap();
        }
        drop(sink);
        let file = AudioFile::create(&first, RecordFormat::Wav, 48_000).unwrap();
        // 4 frames a file
        let files = Files {
            first: first.clone(),
            part: Arc::new(AtomicUsize::new(1)),
            format: RecordFormat::Wav,
            sample_rate: 48_000,
            samples_per_file: Some(8),
        };
        let written = write(queue, file, &AtomicBool::new(true), &files);
        assert!(written.failure.is_none());
        assert_eq!(files.part.load(Ordering::Acquire), 3);
        assert!((written.seconds - 10.0 / 48_000.0).abs() < 1e-12);
        let frames: Vec<u32> = [first.clone(), dir.join("set 2.wav"), dir.join("set 3.wav")]
            .iter()
            .map(|p| hound::WavReader::open(p).unwrap().duration())
            .collect();
        assert_eq!(frames, [4, 4, 2]);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn tracklist_from_the_start_of_the_recording() {
        assert_eq!(tracklist_text(&plays(), 0), "0:00:01 deadmau5 - Strobe\n1:02:06 Untitled \"live\"\n");
    }

    #[test]
    fn cue_sheet() {
        let cue = super::cue_sheet(&plays(), 0, "Prisme set.wav");
        assert_eq!(
            cue,
            "TITLE \"Prisme set\"\nFILE \"Prisme set.wav\" WAVE\n  TRACK 01 AUDIO\n    TITLE \"Strobe\"\n    PERFORMER \"deadmau5\"\n    INDEX 01 00:01:00\n  TRACK 02 AUDIO\n    TITLE \"Untitled 'live'\"\n    INDEX 01 62:06:37\n"
        );
    }
}

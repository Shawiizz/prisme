//! Separated stems stored under a folder of Prisme's own ([`store_under`]), never beside their
//! tracks: Prisme does not write into the music, and a library on another drive or a read-only
//! one has its stems all the same. A track has a folder named after a hash of its path, and in
//! it one folder per version of its file (its size and the time it was written): the stems of a
//! track that changed are not found, and go once those of its new version are stored.
//!
//! Each stem is a 16-bit FLAC at the track's own rate and length, at half its level (a track
//! mastered over full scale leaves stems above it too). What no stem holds is never stored:
//! it is the track minus its stems.
//!
//! A separation is named after the models that made it (`made`): the separations of other
//! models stay beside it. One stopped short is kept apart ([`pause_under`]) and taken up again
//! where it stopped, the next time its track is separated by the same models.

use std::borrow::Cow;
use std::io::{BufReader, BufWriter, Read, Write};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use prisme_media::{DecodeStream, TrackAudio};
use rubato::audioadapter_buffers::direct::{InterleavedSlice, SequentialSliceOfVecs};
use rubato::{Fft, FixedSync, Resampler};

use crate::network::MaskNetwork;
use crate::separate::{Separation, Separator};
use crate::StemsError;

const STORED_GAIN: f32 = 0.5;

/// The folder the separations are stored under.
static STORE: OnceLock<PathBuf> = OnceLock::new();

/// Stores the separations under `folder` from now on.
pub fn store_under(folder: PathBuf) {
    let _ = STORE.set(folder);
}

/// The folder the separations stopped short are kept in, and the room they may take there;
/// none are kept without it.
static PAUSED: OnceLock<(PathBuf, u64)> = OnceLock::new();

/// Keeps the separations stopped short under `folder` from now on ([`TrackSeparation::pause`]),
/// to take them up where they stopped: the latest, within `room` bytes. Those a write left
/// unfinished (Prisme stopped meanwhile) go.
pub fn pause_under(folder: PathBuf, room: u64) {
    if PAUSED.set((folder.clone(), room)).is_ok() {
        remove_unfinished(&folder);
    }
}

/// What tells a separation of `track`'s `stems` by the models `made` from another.
fn paused_id(track: &Path, stems: &[String], made: &str) -> String {
    format!("{}\n{}\n{made}", track.display(), stems.join("+"))
}

/// FNV-1a of `bytes`, to name what is kept by what it is of.
fn hash(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325_u64, |h, &b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3))
}

/// Where the separation `id` is kept stopped short, under a name hashed from it.
fn paused_path(id: &str) -> Option<PathBuf> {
    Some(PAUSED.get()?.0.join(format!("{:016x}.partial", hash(id.as_bytes()))))
}

/// The file of `track` as it is now: its size, and when it was written (ns).
fn file_stamp(track: &Path) -> Option<[u8; 24]> {
    let meta = std::fs::metadata(track).ok().filter(std::fs::Metadata::is_file)?;
    let written = meta.modified().ok()?.duration_since(UNIX_EPOCH).ok()?.as_nanos();
    let mut stamp = [0; 24];
    stamp[..8].copy_from_slice(&meta.len().to_le_bytes());
    stamp[8..].copy_from_slice(&written.to_le_bytes());
    Some(stamp)
}

/// Where `stem` of `track` as it is now, separated by the models `made`, is stored: `None`
/// for a file that is not there, or without a folder to store under.
pub fn stem_path(track: &Path, stem: &str, made: &str) -> Option<PathBuf> {
    let track_folder = format!("{:016x}", hash(track.to_string_lossy().as_bytes()));
    let version = format!("{:016x}", hash(&file_stamp(track)?));
    Some(STORE.get()?.join(track_folder).join(version).join(format!("{stem}.{made}.flac")))
}

/// Whether `track` as it is now has `stem` stored by the models `made`.
pub fn has_stem(track: &Path, stem: &str, made: &str) -> bool {
    stem_path(track, stem, made).is_some_and(|p| p.is_file())
}

/// Separates `track` with each separator in turn and stores every stem, as made by `made`.
///
/// `progress(done, total)` counts the chunks of all the separators: returning `false` cancels,
/// keeping the stems of the separators already through.
pub fn separate_file<N: MaskNetwork>(
    separators: &mut [&mut Separator<N>],
    track: &Path,
    made: &str,
    mut progress: impl FnMut(usize, usize) -> bool,
) -> Result<Vec<PathBuf>, StemsError> {
    let mut separation = TrackSeparation::open(separators, track, made, None, None)?;
    let mut stored = Vec::new();
    while !separation.is_done() {
        separation.step(separators, || None)?;
        stored.extend(separation.store_through()?);
        if !progress(separation.done(), separation.chunks()) {
            return Err(StemsError::Cancelled);
        }
    }
    Ok(stored)
}

/// A track being separated by several separators, whose stems can be read as they come.
///
/// Played, the track is separated where it plays: every separator works on the chunks there
/// first, and on those ahead of it ([`Separator::step`]), in turns that keep them abreast, so
/// that all the stems come there at once. Otherwise the separators work one after the other
/// from the start, and the stems of each are stored as soon as it is through.
pub struct TrackSeparation {
    track: PathBuf,
    sample_rate: u32,
    frames: usize,
    /// The track at each separator's rate, left and right.
    inputs: Vec<(u32, [Vec<f32>; 2])>,
    runs: Vec<Run>,
    abreast: bool,
}

/// What one separator does of a [`TrackSeparation`].
struct Run {
    /// Its rate, an index into `inputs`.
    input: usize,
    sample_rate: u32,
    stems: Vec<String>,
    targets: Vec<PathBuf>,
    /// `None` once its stems are stored.
    separation: Option<Separation>,
    chunks: usize,
    /// Brings what is final of its stems back to the track's rate, when it separates at
    /// another: one for every read, as building one takes longer than what it reads.
    back: Option<Mutex<Fft<f32>>>,
    /// What tells its separation from another's, kept stopped short ([`paused_id`]).
    id: String,
}

impl TrackSeparation {
    /// The separation of `track` by `separators`, its stems stored as made by `made`: `audio`
    /// is the track decoded already, else it is decoded here; `around` is the frame it is
    /// played from.
    pub fn open<N: MaskNetwork>(
        separators: &[&mut Separator<N>],
        track: &Path,
        made: &str,
        audio: Option<&TrackAudio>,
        around: Option<usize>,
    ) -> Result<Self, StemsError> {
        let (sample_rate, channels) = match audio {
            Some(audio) => (audio.sample_rate(), planar(audio)),
            None => decode(track).map(|(rate, samples)| (rate, deinterleave(&samples)))?,
        };
        let frames = channels[0].len();
        let mut rates: Vec<u32> = Vec::new();
        for separator in separators {
            if !rates.contains(&separator.sample_rate()) {
                rates.push(separator.sample_rate());
            }
        }
        // the other rates resampled from the track, which then goes to its own rate as it is
        let resampled = rates
            .iter()
            .map(|&rate| {
                (rate != sample_rate).then(|| resample_planar(&channels, sample_rate, rate)).transpose()
            })
            .collect::<Result<Vec<_>, _>>()?;
        let mut channels = Some(channels);
        let inputs: Vec<(u32, [Vec<f32>; 2])> = rates
            .iter()
            .zip(resampled)
            .map(|(&rate, input)| {
                (rate, input.unwrap_or_else(|| channels.take().expect("one rate is the track's")))
            })
            .collect();
        let mut runs = Vec::new();
        for separator in separators {
            let rate = separator.sample_rate();
            let input = rates.iter().position(|&r| r == rate).expect("every rate has its input");
            let len = inputs[input].1[0].len();
            let anchor = around.map_or(0, |frame| at_rate(frame, sample_rate, rate));
            let stems = separator.stems().to_vec();
            let id = paused_id(track, &stems, made);
            let separation =
                resumed(separator, track, &id, len, anchor).unwrap_or_else(|| separator.begin(len, anchor));
            let targets = stems
                .iter()
                .map(|stem| stem_path(track, stem, made))
                .collect::<Option<Vec<_>>>()
                .ok_or_else(|| {
                StemsError::Track(format!("no place to store the stems of {}", track.display()))
            })?;
            let back =
                (rate != sample_rate).then(|| resampler(rate, sample_rate).map(Mutex::new)).transpose()?;
            runs.push(Run {
                input,
                sample_rate: rate,
                stems,
                targets,
                chunks: separation.chunks(),
                separation: Some(separation),
                back,
                id,
            });
        }
        Ok(Self { track: track.to_owned(), sample_rate, frames, inputs, runs, abreast: around.is_some() })
    }

    pub fn track(&self) -> &Path {
        &self.track
    }

    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    pub fn frames(&self) -> usize {
        self.frames
    }

    /// The chunks of every separator.
    pub fn chunks(&self) -> usize {
        self.runs.iter().map(|r| r.chunks).sum()
    }

    /// The chunks through.
    pub fn done(&self) -> usize {
        self.runs.iter().map(Run::done).sum()
    }

    pub fn is_done(&self) -> bool {
        self.done() == self.chunks()
    }

    /// Separates one more chunk, with the separators given to [`Self::open`]: where frame
    /// `at` of the track is played, if it is.
    pub fn step<N: MaskNetwork>(
        &mut self,
        separators: &mut [&mut Separator<N>],
        at: impl Fn() -> Option<usize>,
    ) -> Result<(), StemsError> {
        let unfinished = |(_, run): &(usize, &Run)| run.done() < run.chunks;
        let behind = if self.abreast {
            let share = |run: &Run| run.done() as f64 / run.chunks as f64;
            self.runs.iter().enumerate().filter(unfinished).min_by(|a, b| share(a.1).total_cmp(&share(b.1)))
        } else {
            self.runs.iter().enumerate().find(unfinished)
        };
        let Some((index, _)) = behind else { return Ok(()) };
        let run = &mut self.runs[index];
        let [left, right] = &self.inputs[run.input].1;
        let separation = run.separation.as_mut().expect("an unfinished run has its separation");
        let rates = (self.sample_rate, run.sample_rate);
        separators[index]
            .step(separation, left, right, || at().map(|frame| at_rate(frame, rates.0, rates.1)))?;
        Ok(())
    }

    /// Each stem, in the order of the separators then of their stems, and the frames of the
    /// track where it is final: islands in order, apart.
    pub fn stems(&self) -> Vec<(&str, Vec<Range<usize>>)> {
        self.runs
            .iter()
            .flat_map(|run| {
                let finished: Vec<Range<usize>> = match &run.separation {
                    Some(separation) => separation
                        .finished()
                        .into_iter()
                        .map(|island| self.track_frames(run, island))
                        .filter(|frames| !frames.is_empty())
                        .collect(),
                    None => std::iter::once(0..self.frames).collect(),
                };
                run.stems.iter().map(move |stem| (stem.as_str(), finished.clone()))
            })
            .collect()
    }

    /// Whether stem `stem` (an index into [`Self::stems`]) is stored, and to be read from
    /// its file rather than with [`Self::read`].
    pub fn is_stored(&self, stem: usize) -> bool {
        self.stem(stem).0.separation.is_none()
    }

    /// Stem `stem` (an index into [`Self::stems`]) over `frames`, final frames of the
    /// track: interleaved, at the track's rate. Not once stored.
    pub fn read(&self, stem: usize, frames: Range<usize>) -> Result<Vec<f32>, StemsError> {
        let (run, local) = self.stem(stem);
        let separation = run.separation.as_ref().expect("a stored stem is not read back");
        let Some(back) = &run.back else {
            let [l, r] = separation.read(local, frames);
            return Ok(interleave(&l, &r));
        };
        let span = input_span(&frames, run.sample_rate, self.sample_rate, self.input_len(run));
        let [l, r] = separation.read(local, span.clone());
        let read = interleave(&l, &r);
        let resampled = resample_with(&mut back.lock().expect("resampler"), &read)?;
        let offset = (span.start as u64 * u64::from(self.sample_rate) / u64::from(run.sample_rate)) as usize;
        let mut out = vec![0.0; frames.len() * 2];
        let from = (frames.start - offset) * 2;
        let available = resampled.len().saturating_sub(from).min(out.len());
        out[..available].copy_from_slice(&resampled[from..from + available]);
        Ok(out)
    }

    /// Keeps what the separators not through went through ([`pause_under`]), to be taken up
    /// again by the next separation of the track by the same models, as long as its file
    /// stays the same: nothing of those that did not start.
    pub fn pause(&self) -> Result<(), StemsError> {
        let (Some(stamp), Some((folder, room))) = (file_stamp(&self.track), PAUSED.get()) else {
            return Ok(());
        };
        for run in &self.runs {
            let (Some(separation), Some(path)) = (&run.separation, paused_path(&run.id)) else { continue };
            if separation.done() == 0 {
                continue;
            }
            std::fs::create_dir_all(folder)?;
            let partial = path.with_extension("partial.part");
            let written = (|| {
                let mut out = BufWriter::new(std::fs::File::create(&partial)?);
                out.write_all(&(run.id.len() as u64).to_le_bytes())?;
                out.write_all(run.id.as_bytes())?;
                out.write_all(&stamp)?;
                separation.save(&mut out)?;
                out.into_inner().map_err(|e| e.into_error())?.sync_all()?;
                std::fs::rename(&partial, &path)
            })();
            if written.is_err() {
                let _ = std::fs::remove_file(&partial);
            }
            written?;
        }
        keep_within(folder, *room);
        Ok(())
    }

    /// Stores the stems of the separators through and not stored yet, and gives their paths.
    pub fn store_through(&mut self) -> Result<Vec<PathBuf>, StemsError> {
        let mut stored = Vec::new();
        for run in &mut self.runs {
            if !run.separation.as_ref().is_some_and(Separation::is_done) {
                continue;
            }
            let stems = run.separation.take().expect("checked above").into_stems();
            for ([l, r], target) in stems.into_iter().zip(&run.targets) {
                let mut stem = resample(&interleave(&l, &r), run.sample_rate, self.sample_rate)?.into_owned();
                stem.resize(self.frames * 2, 0.0);
                store(target, &encode(&stem, self.sample_rate)?)?;
                stored.push(target.clone());
            }
            if let Some(path) = paused_path(&run.id) {
                let _ = std::fs::remove_file(path);
            }
        }
        Ok(stored)
    }

    /// The run of stem `stem`, and the stem's index in it.
    fn stem(&self, stem: usize) -> (&Run, usize) {
        let mut index = stem;
        for run in &self.runs {
            if index < run.stems.len() {
                return (run, index);
            }
            index -= run.stems.len();
        }
        panic!("no stem {stem}");
    }

    fn input_len(&self, run: &Run) -> usize {
        self.inputs[run.input].1[0].len()
    }

    /// The frames of the track that `finished` samples of a run make final: all of them at
    /// the track's rate, else those the resampler finds enough samples around.
    fn track_frames(&self, run: &Run, finished: Range<usize>) -> Range<usize> {
        if run.sample_rate == self.sample_rate {
            return finished;
        }
        let len = self.input_len(run);
        let (from, to) = (u64::from(run.sample_rate), u64::from(self.sample_rate));
        let margin = RESAMPLING_MARGIN + aligned_step(run.sample_rate, self.sample_rate);
        let start = if finished.start == 0 {
            0
        } else {
            ((finished.start + margin) as u64 * to).div_ceil(from) as usize
        };
        let end = if finished.end == len {
            self.frames
        } else {
            (finished.end.saturating_sub(RESAMPLING_MARGIN + 1) as u64 * to / from) as usize
        };
        start.min(end).min(self.frames)..end.min(self.frames)
    }
}

impl Run {
    fn done(&self) -> usize {
        self.separation.as_ref().map_or(self.chunks, Separation::done)
    }
}

/// Samples a resampled stretch needs on either side to come out as in the whole signal.
const RESAMPLING_MARGIN: usize = 4096;

/// Frame `frame` of a track at `from` as a sample at `to`, early enough to be resampled.
fn at_rate(frame: usize, from: u32, to: u32) -> usize {
    let at = (frame as u64 * u64::from(to) / u64::from(from)) as usize;
    let margin = if to == from { 0 } else { RESAMPLING_MARGIN + aligned_step(to, from) };
    at.saturating_sub(margin)
}

/// The step at which the samples at `from` and the frames at `to` fall at the same time.
fn aligned_step(from: u32, to: u32) -> usize {
    let (mut a, mut b) = (from, to);
    while b != 0 {
        (a, b) = (b, a % b);
    }
    (from / a) as usize
}

/// The samples at `from` that give `frames` at `to` once resampled: the stretch over them
/// with [`RESAMPLING_MARGIN`] either side, starting at a whole [`aligned_step`].
fn input_span(frames: &Range<usize>, from: u32, to: u32, len: usize) -> Range<usize> {
    let (rate_in, rate_out) = (u64::from(from), u64::from(to));
    let step = aligned_step(from, to);
    let start = (frames.start as u64 * rate_in / rate_out) as usize;
    let start = start.saturating_sub(RESAMPLING_MARGIN) / step * step;
    let end = (frames.end as u64 * rate_in).div_ceil(rate_out) as usize + RESAMPLING_MARGIN;
    start..end.min(len)
}

fn interleave(left: &[f32], right: &[f32]) -> Vec<f32> {
    left.iter().zip(right).flat_map(|(a, b)| [*a, *b]).collect()
}

/// The separation `id` of `track` kept stopped short, taken up again by `separator`, for its
/// input of `len` samples played from `anchor`: `None` without one, or once its track's file
/// changed or it was cut otherwise, when it goes.
fn resumed<N: MaskNetwork>(
    separator: &Separator<N>,
    track: &Path,
    id: &str,
    len: usize,
    anchor: usize,
) -> Option<Separation> {
    let path = paused_path(id)?;
    let file = std::fs::File::open(&path).ok()?;
    let read = || -> std::io::Result<Option<Separation>> {
        let mut from = BufReader::new(file);
        let mut size = [0; 8];
        from.read_exact(&mut size)?;
        let mut kept = vec![0; (u64::from_le_bytes(size) as usize).min(64 * 1024)];
        from.read_exact(&mut kept)?;
        let mut stamp = [0; 24];
        from.read_exact(&mut stamp)?;
        if kept != id.as_bytes() || Some(stamp) != file_stamp(track) {
            return Ok(None);
        }
        separator.resume(len, anchor, &mut from)
    };
    let separation = read().ok().flatten();
    if separation.is_none() {
        let _ = std::fs::remove_file(&path);
    }
    separation
}

/// The separations stopped short kept in `folder` beyond `room` bytes go, the oldest first;
/// the latest stays whatever its size.
fn keep_within(folder: &Path, room: u64) {
    let Ok(entries) = std::fs::read_dir(folder) else { return };
    let mut kept: Vec<(SystemTime, u64, PathBuf)> = entries
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "partial"))
        .filter_map(|e| {
            let meta = e.metadata().ok()?;
            Some((meta.modified().ok()?, meta.len(), e.path()))
        })
        .collect();
    kept.sort_by(|a, b| b.0.cmp(&a.0));
    let mut used = 0;
    for (index, (_, len, path)) in kept.into_iter().enumerate() {
        used += len;
        if index > 0 && used > room {
            let _ = std::fs::remove_file(path);
        }
    }
}

/// The separations stopped short `folder` holds half written go.
fn remove_unfinished(folder: &Path) {
    let Ok(entries) = std::fs::read_dir(folder) else { return };
    for entry in entries.flatten().filter(|e| e.path().extension().is_some_and(|x| x == "part")) {
        let _ = std::fs::remove_file(entry.path());
    }
}

fn store(target: &Path, bytes: &[u8]) -> Result<(), StemsError> {
    let version = target.parent().expect("a stem path has a folder");
    std::fs::create_dir_all(version)?;
    let partial = target.with_extension("flac.part");
    std::fs::write(&partial, bytes)?;
    std::fs::rename(&partial, target)?;
    remove_past_versions(version);
    Ok(())
}

/// The stems of the versions of a track before `version`, the folder of its latest, go.
fn remove_past_versions(version: &Path) {
    let Some(versions) = version.parent().and_then(|track| std::fs::read_dir(track).ok()) else { return };
    for past in versions.flatten().filter(|e| e.path() != version) {
        let _ = std::fs::remove_dir_all(past.path());
    }
}

/// The `stem` of a track stored by the models `made`, its decoded audio `frames` frames at
/// `sample_rate`: `None` when there is none, or when it does not match that audio.
pub fn load_stem(
    track: &Path,
    stem: &str,
    made: &str,
    frames: usize,
    sample_rate: u32,
) -> Result<Option<TrackAudio>, StemsError> {
    let Some(path) = stem_path(track, stem, made).filter(|p| p.is_file()) else { return Ok(None) };
    let (rate, mut samples) = decode(&path)?;
    if rate != sample_rate || samples.len() != frames * 2 {
        return Ok(None);
    }
    samples.iter_mut().for_each(|s| *s /= STORED_GAIN);
    Ok(Some(TrackAudio::from_interleaved(rate, samples)))
}

fn decode(path: &Path) -> Result<(u32, Vec<f32>), StemsError> {
    let media = |e: prisme_media::MediaError| StemsError::Track(e.to_string());
    let mut stream = DecodeStream::open(path).map_err(media)?;
    let mut samples = Vec::with_capacity(stream.estimated_frames() * 2);
    while stream.next_chunk(&mut samples).map_err(media)? {}
    Ok((stream.sample_rate(), samples))
}

/// Interleaved stereo from one rate to another, aligned (the resampler's delay removed).
fn resample(samples: &[f32], from: u32, to: u32) -> Result<Cow<'_, [f32]>, StemsError> {
    if from == to {
        return Ok(Cow::Borrowed(samples));
    }
    resample_with(&mut resampler(from, to)?, samples).map(Cow::Owned)
}

/// A stereo resampler from one rate to another.
fn resampler(from: u32, to: u32) -> Result<Fft<f32>, StemsError> {
    Fft::new(from as usize, to as usize, 1024, 2, FixedSync::Both).map_err(|e| resampling(&e))
}

/// Interleaved stereo through `resampler`, aligned (its delay removed).
fn resample_with(resampler: &mut Fft<f32>, samples: &[f32]) -> Result<Vec<f32>, StemsError> {
    let frames = samples.len() / 2;
    let input = InterleavedSlice::new(samples, 2, frames).map_err(|e| resampling(&e))?;
    let output = resampler.process_all(&input, frames, None).map_err(|e| resampling(&e))?;
    Ok(output.take_data())
}

/// [`resample`] of a left and a right channel.
fn resample_planar(channels: &[Vec<f32>; 2], from: u32, to: u32) -> Result<[Vec<f32>; 2], StemsError> {
    let frames = channels[0].len();
    let input = SequentialSliceOfVecs::new(channels, 2, frames).map_err(|e| resampling(&e))?;
    let output = resampler(from, to)?.process_all(&input, frames, None).map_err(|e| resampling(&e))?;
    Ok(deinterleave(&output.take_data()))
}

fn resampling(e: &dyn std::fmt::Display) -> StemsError {
    StemsError::Track(format!("resampling: {e}"))
}

fn deinterleave(samples: &[f32]) -> [Vec<f32>; 2] {
    let (left, right) = samples.chunks_exact(2).map(|f| (f[0], f[1])).unzip();
    [left, right]
}

/// A decoded track as left and right, read a block at a time.
fn planar(audio: &TrackAudio) -> [Vec<f32>; 2] {
    let mut channels = [Vec::with_capacity(audio.frames()), Vec::with_capacity(audio.frames())];
    audio.for_each_block(1 << 16, |block| {
        for frame in block.chunks_exact(2) {
            channels[0].push(frame[0]);
            channels[1].push(frame[1]);
        }
    });
    channels
}

fn encode(samples: &[f32], sample_rate: u32) -> Result<Vec<u8>, StemsError> {
    use flacenc::component::BitRepr;
    use flacenc::error::Verify;

    let error = |e: &dyn std::fmt::Debug| StemsError::Track(format!("FLAC encoding: {e:?}"));
    let ints: Vec<i32> =
        samples.iter().map(|s| (s * STORED_GAIN * 32768.0).round().clamp(-32768.0, 32767.0) as i32).collect();
    let config = flacenc::config::Encoder::default().into_verified().map_err(|e| error(&e))?;
    let source = flacenc::source::MemSource::from_samples(&ints, 2, 16, sample_rate as usize);
    let stream =
        flacenc::encode_with_fixed_block_size(&config, source, config.block_size).map_err(|e| error(&e))?;
    let mut sink = flacenc::bitsink::ByteSink::new();
    stream.write(&mut sink).map_err(|e| error(&e))?;
    let mut bytes = sink.as_slice().to_vec();
    // The encoder counts the shorter last block in STREAMINFO's minimum block size, which the
    // specification excludes; decoders (symphonia) then take the stream for a variable-block
    // one and reject its fixed-block frames. Minimum = maximum, as the blocks are fixed.
    if bytes.len() >= 12 && &bytes[..4] == b"fLaC" {
        bytes.copy_within(10..12, 8);
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_stems_of_past_versions_of_a_track_go() {
        let track = std::env::temp_dir().join(format!("prisme-versions-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&track);
        for version in ["past", "latest", "older"] {
            std::fs::create_dir_all(track.join(version)).unwrap();
            std::fs::write(track.join(version).join("vocals.fast.flac"), b"stem").unwrap();
        }
        remove_past_versions(&track.join("latest"));
        let left: Vec<_> = std::fs::read_dir(&track).unwrap().flatten().map(|e| e.file_name()).collect();
        assert_eq!(left, ["latest"]);
        assert!(track.join("latest/vocals.fast.flac").is_file());
        std::fs::remove_dir_all(&track).unwrap();
    }

    #[test]
    fn the_separations_stopped_short_keep_to_their_room_the_latest_first() {
        let folder = std::env::temp_dir().join(format!("prisme-kept-room-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let at = |s: u64| UNIX_EPOCH + std::time::Duration::from_secs(1_000_000 + s);
        for (name, len, written) in [("old", 40, 1), ("mid", 40, 2), ("new", 40, 3), ("big", 500, 4)] {
            let file = std::fs::File::create(folder.join(format!("{name}.partial"))).unwrap();
            file.set_len(len).unwrap();
            file.set_modified(at(written)).unwrap();
        }
        std::fs::write(folder.join("cut.partial.part"), b"half").unwrap();
        let names = || {
            let mut names: Vec<String> = std::fs::read_dir(&folder)
                .unwrap()
                .flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect();
            names.sort();
            names
        };
        remove_unfinished(&folder);
        assert_eq!(
            names(),
            ["big.partial", "mid.partial", "new.partial", "old.partial"],
            "the half written gone"
        );
        keep_within(&folder, 100);
        assert_eq!(names(), ["big.partial"], "the latest kept, over the room on its own");
        std::fs::remove_file(folder.join("big.partial")).unwrap();
        for name in ["a", "b", "c"] {
            std::fs::write(folder.join(format!("{name}.partial")), [0; 40]).unwrap();
        }
        keep_within(&folder, 100);
        assert_eq!(names().len(), 2, "within the room");
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn resampling_there_and_back_keeps_the_signal_in_place() {
        let frames = 48_000;
        let tone: Vec<f32> = (0..frames)
            .flat_map(|i| {
                let v = (i as f32 * 2.0 * std::f32::consts::PI * 440.0 / 48_000.0).sin() * 0.5;
                [v, -v]
            })
            .collect();
        let down = resample(&tone, 48_000, 44_100).unwrap();
        let mut back = resample(&down, 44_100, 48_000).unwrap().into_owned();
        back.resize(tone.len(), 0.0);
        let middle = 2000..tone.len() - 2000;
        let err =
            tone[middle.clone()].iter().zip(&back[middle]).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
        assert!(err < 1e-3, "max error {err}");
    }
}

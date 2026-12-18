//! Separating audio files and reading their stored stems back.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use prisme_stems::track::{has_stem, load_stem, separate_file, stem_path, TrackSeparation};
use prisme_stems::{CpuNetwork, Separator, Weights};

fn load(name: &str) -> Separator<CpuNetwork> {
    let weights =
        Weights::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data").join(name)).unwrap();
    Separator::new(CpuNetwork::new(weights))
}

fn separator() -> Separator<CpuNetwork> {
    load("tiny_roformer.safetensors")
}

/// Where the stems of the tests in this file are stored, apart from their tracks.
fn store() -> &'static Path {
    static STORE: OnceLock<PathBuf> = OnceLock::new();
    STORE.get_or_init(|| {
        let store = std::env::temp_dir().join(format!("prisme-stems-store-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&store);
        prisme_stems::track::store_under(store.clone());
        store
    })
}

fn folder(name: &str) -> PathBuf {
    store();
    let dir = std::env::temp_dir().join(format!("prisme-stems-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A loud stereo WAV, peaking over full scale like a hot master.
fn write_track(path: &Path, rate: u32, frames: usize) -> Vec<f32> {
    let samples: Vec<f32> =
        (0..frames * 2).map(|i| ((i * 7919 % 2003) as f32 / 1001.5 - 1.0) * 1.3).collect();
    let spec = hound::WavSpec {
        channels: 2,
        sample_rate: rate,
        bits_per_sample: 32,
        sample_format: hound::SampleFormat::Float,
    };
    let mut w = hound::WavWriter::create(path, spec).unwrap();
    samples.iter().for_each(|s| w.write_sample(*s).unwrap());
    w.finalize().unwrap();
    samples
}

#[test]
fn stored_vocals_read_back_as_separated() {
    let dir = folder("same-rate");
    let track = dir.join("track.wav");
    let samples = write_track(&track, 44_100, 3000);
    let mut separator = separator();
    let (left, right): (Vec<f32>, Vec<f32>) = samples.chunks_exact(2).map(|f| (f[0], f[1])).unzip();
    let [l, r] = separator.separate(&left, &right, |_, _| true).unwrap().remove(0);

    assert!(!has_stem(&track, "vocals", "test"));
    separate_file(&mut [&mut separator], &track, "test", |_, _| true).unwrap();
    assert!(has_stem(&track, "vocals", "test"));
    let vocals = load_stem(&track, "vocals", "test", 3000, 44_100).unwrap().expect("vocals stored");
    assert_eq!((vocals.frames(), vocals.sample_rate()), (3000, 44_100));
    // 16 bits at half level: steps of 2 / 32768, and nothing beyond twice full scale
    let stored = |v: f32| v.clamp(-2.0, 32767.0 / 16384.0);
    let err = (0..3000usize)
        .map(|i| {
            let (a, b) = vocals.frame(i as isize);
            (a - stored(l[i])).abs().max((b - stored(r[i])).abs())
        })
        .fold(0.0, f32::max);
    assert!(err <= 1.0 / 32768.0 + 1e-7, "max error {err}");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn vocals_keep_the_rate_and_length_of_their_track() {
    let dir = folder("other-rate");
    let track = dir.join("track.wav");
    write_track(&track, 48_000, 4321);
    separate_file(&mut [&mut separator()], &track, "test", |_, _| true).unwrap();
    let vocals = load_stem(&track, "vocals", "test", 4321, 48_000).unwrap().expect("vocals stored");
    assert_eq!((vocals.frames(), vocals.sample_rate()), (4321, 48_000));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn vocals_of_another_version_of_the_file_are_ignored() {
    let dir = folder("stale");
    let track = dir.join("track.wav");
    write_track(&track, 44_100, 3000);
    separate_file(&mut [&mut separator()], &track, "test", |_, _| true).unwrap();
    assert!(load_stem(&track, "vocals", "test", 2999, 44_100).unwrap().is_none());
    assert!(load_stem(&track, "vocals", "test", 3000, 48_000).unwrap().is_none());
    assert!(stem_path(&track, "vocals", "test").unwrap().is_file());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn stems_are_stored_in_the_stems_folder_and_nothing_is_written_beside_the_track() {
    let dir = folder("beside");
    let track = dir.join("track.wav");
    write_track(&track, 44_100, 3000);
    separate_file(&mut [&mut separator()], &track, "test", |_, _| true).unwrap();
    let stored = stem_path(&track, "vocals", "test").unwrap();
    assert!(stored.starts_with(store()) && stored.is_file());
    let beside: Vec<_> = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.file_name()).collect();
    assert_eq!(beside, ["track.wav"]);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn stems_of_a_track_that_changed_are_not_found_and_go_with_the_next_ones() {
    let dir = folder("changed-file");
    let track = dir.join("track.wav");
    write_track(&track, 44_100, 3000);
    separate_file(&mut [&mut separator()], &track, "test", |_, _| true).unwrap();
    let before = stem_path(&track, "vocals", "test").unwrap();
    assert!(has_stem(&track, "vocals", "test"));

    let written = std::fs::metadata(&track).unwrap().modified().unwrap();
    let file = std::fs::OpenOptions::new().write(true).open(&track).unwrap();
    file.set_modified(written + std::time::Duration::from_secs(5)).unwrap();
    assert!(!has_stem(&track, "vocals", "test"), "its time of writing changed");
    assert!(before.is_file(), "the stems before stay until the new ones come");

    separate_file(&mut [&mut separator()], &track, "test", |_, _| true).unwrap();
    assert!(has_stem(&track, "vocals", "test"));
    assert!(!before.is_file(), "the stems of the version before go");

    write_track(&track, 44_100, 3500);
    assert!(!has_stem(&track, "vocals", "test"), "its size changed");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_cancelled_separation_stores_nothing() {
    let dir = folder("cancelled");
    let track = dir.join("track.wav");
    write_track(&track, 44_100, 3000);
    assert!(separate_file(&mut [&mut separator()], &track, "test", |_, _| false).is_err());
    assert!(!has_stem(&track, "vocals", "test"));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn several_separators_store_all_their_stems_and_count_all_their_chunks() {
    let dir = folder("several");
    let track = dir.join("track.wav");
    write_track(&track, 44_100, 3000);
    let (mut vocals, mut others) = (separator(), load("tiny_roformer_stems.safetensors"));
    let chunks = vocals.chunks(3000) + others.chunks(3000);
    let mut seen = Vec::new();
    let stored = separate_file(&mut [&mut vocals, &mut others], &track, "test", |done, total| {
        seen.push((done, total));
        true
    })
    .unwrap();
    assert_eq!(stored.len(), 3);
    assert_eq!(seen.last(), Some(&(chunks, chunks)));
    assert!(seen.windows(2).all(|w| w[1].0 == w[0].0 + 1));
    for stem in ["vocals", "drums", "bass"] {
        assert!(load_stem(&track, stem, "test", 3000, 44_100).unwrap().is_some(), "{stem}");
    }
    std::fs::remove_dir_all(dir).unwrap();
}

/// Played from its middle, a track gets its stems there first; played then from near its
/// start, there next: what is final reads as it ends up, and as it is stored.
#[test]
fn a_played_track_gets_its_stems_around_where_it_plays() {
    for rate in [44_100, 48_000] {
        let dir = folder(&format!("played-{rate}"));
        let track = dir.join("track.wav");
        let frames = 90_000;
        write_track(&track, rate, frames);
        let mut overlapping = Weights::load(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/tiny_roformer_stems.safetensors"),
        )
        .unwrap();
        overlapping.geometry.config.overlap = 4.0;
        let (mut vocals, mut others) = (separator(), Separator::new(CpuNetwork::new(overlapping)));
        let separators = &mut [&mut vocals, &mut others];
        let (around, jumped) = (50_000, 5_000);
        let mut separation = TrackSeparation::open(separators, &track, "test", None, Some(around)).unwrap();

        let holds =
            |islands: &[std::ops::Range<usize>], frame: usize| islands.iter().any(|i| i.contains(&frame));
        let mut seen: Vec<Vec<(std::ops::Range<usize>, Vec<f32>)>> = vec![Vec::new(); 3];
        let mut reached = [None; 3];
        let mut jumps = [None; 3];
        while !separation.is_done() {
            let all_there = reached.iter().all(Option::is_some);
            let playing = if all_there { jumped } else { around };
            separation.step(separators, || Some(playing)).unwrap();
            for (stem, (_, finished)) in separation.stems().into_iter().enumerate() {
                for (before, _) in &seen[stem] {
                    assert!(
                        finished.iter().any(|i| i.start <= before.start && i.end >= before.end),
                        "the final frames grow"
                    );
                }
                if holds(&finished, around) && reached[stem].is_none() {
                    reached[stem] = Some(separation.done());
                }
                if all_there && holds(&finished, jumped) && jumps[stem].is_none() {
                    jumps[stem] = Some(separation.done());
                }
                for island in finished {
                    let read = separation.read(stem, island.clone()).unwrap();
                    seen[stem].push((island, read));
                }
            }
        }
        let last_reached = reached.iter().flatten().max().copied().expect("the frame played gets its stems");
        for done in jumps {
            let done = done.expect("the frame jumped to gets its stems");
            assert!(
                (done - last_reached) * 4 < separation.chunks(),
                "the frame jumped to next: {done} of {}, from {last_reached}",
                separation.chunks()
            );
        }
        for done in reached {
            let done = done.expect("the frame played gets its stems");
            assert!(
                done * 4 < separation.chunks(),
                "the frame played first: {done} of {}",
                separation.chunks()
            );
        }
        let names: Vec<String> = separation.stems().iter().map(|(name, _)| name.to_string()).collect();
        assert_eq!(names, ["vocals", "drums", "bass"]);
        for (stem, reads) in seen.iter().enumerate() {
            assert!(reads.len() > 2, "{} came in parts", names[stem]);
            let whole = separation.read(stem, 0..frames).unwrap();
            for (range, read) in reads {
                let err = read
                    .iter()
                    .zip(&whole[range.start * 2..range.end * 2])
                    .map(|(a, b)| (a - b).abs())
                    .fold(0.0, f32::max);
                assert!(err < 1e-5, "{} at {rate} Hz over {range:?}: {err}", names[stem]);
            }
        }
        let wholes: Vec<Vec<f32>> = (0..3).map(|stem| separation.read(stem, 0..frames).unwrap()).collect();
        assert_eq!(separation.store_through().unwrap().len(), 3);
        for (name, whole) in names.iter().zip(&wholes) {
            let stored = load_stem(&track, name, "test", frames, rate).unwrap().expect("stored");
            let err = (0..frames)
                .map(|i| {
                    let (a, b) = stored.frame(i as isize);
                    let clamp = |v: f32| v.clamp(-2.0, 32767.0 / 16384.0);
                    (a - clamp(whole[2 * i])).abs().max((b - clamp(whole[2 * i + 1])).abs())
                })
                .fold(0.0, f32::max);
            assert!(err <= 1.0 / 32768.0 + 1e-6, "{name} at {rate} Hz stored: {err}");
        }
        std::fs::remove_dir_all(dir).unwrap();
    }
}

/// A track handed over decoded, as a deck holds it, separates as when it is read from its file.
#[test]
fn a_decoded_track_separates_as_its_file() {
    for rate in [44_100, 48_000] {
        let dir = folder(&format!("decoded-{rate}"));
        let track = dir.join("track.wav");
        let frames = 20_000;
        write_track(&track, rate, frames);
        let decoded = prisme_media::decode_file(&track).unwrap();
        let stems = |audio: Option<&prisme_media::TrackAudio>| {
            let mut separator = separator();
            let separators = &mut [&mut separator];
            let mut separation =
                TrackSeparation::open(separators, &track, "test", audio, Some(frames / 2)).unwrap();
            while !separation.is_done() {
                separation.step(separators, || None).unwrap();
            }
            separation.read(0, 0..frames).unwrap()
        };
        assert_eq!(stems(Some(&decoded)), stems(None), "at {rate} Hz");
        std::fs::remove_dir_all(dir).unwrap();
    }
}

/// A model asking for four chunks over each sample can be held to two: half the chunks.
#[test]
fn fewer_overlapping_chunks_can_be_asked_for() {
    let weights = || {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/tiny_roformer.safetensors");
        let mut weights = Weights::load(&path).unwrap();
        weights.geometry.config.overlap = 4.0;
        weights
    };
    let chunk = weights().geometry.config.chunk_samples();
    let len = chunk * 8;
    let full = Separator::new(CpuNetwork::new(weights()));
    let halved = Separator::new(CpuNetwork::new(weights())).overlapping_at_most(2.0);
    let more = Separator::new(CpuNetwork::new(weights())).overlapping_at_most(8.0);
    assert_eq!(full.chunks(len), 29);
    assert_eq!(halved.chunks(len), 15);
    assert_eq!(more.chunks(len), full.chunks(len), "never more than the model asks for");
}

/// Separated from where a deck plays, then from where it jumps to, the chunks blend into the
/// stems they make separated in order, however much they overlap.
#[test]
fn chunks_separated_out_of_order_blend_as_in_order() {
    let len = 10_000;
    let left: Vec<f32> = (0..len).map(|i| ((i * 7919 % 2003) as f32 / 1001.5 - 1.0) * 0.8).collect();
    let right: Vec<f32> = left.iter().rev().copied().collect();
    for overlap in [1.0, 8.0 / 7.0, 4.0 / 3.0, 2.0] {
        let mut weights = Weights::load(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/tiny_bs_roformer.safetensors"),
        )
        .unwrap();
        weights.geometry.config.overlap = overlap;
        let mut separator = Separator::new(CpuNetwork::new(weights));
        let in_order = separator.separate(&left, &right, |_, _| true).unwrap();

        let mut separation = separator.begin(len, 6_000);
        let steps = std::cell::Cell::new(0);
        let playing = || Some(if steps.get() < 3 { 6_000 } else { 1_500 });
        while separator.step(&mut separation, &left, &right, playing).unwrap() {
            steps.set(steps.get() + 1);
        }
        assert_eq!(steps.get(), separator.chunks(len));
        let out_of_order = separation.into_stems();
        let err = in_order
            .iter()
            .flatten()
            .zip(out_of_order.iter().flatten())
            .flat_map(|(a, b)| a.iter().zip(b).map(|(a, b)| (a - b).abs()))
            .fold(0.0, f32::max);
        assert!(err < 1e-6, "overlap {overlap}: {err}");
    }
}

/// Many chunks over each sample: a separation stopped halfway has some through, some not.
fn overlapping() -> Separator<CpuNetwork> {
    let mut weights = Weights::load(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/tiny_roformer_stems.safetensors"),
    )
    .unwrap();
    weights.geometry.config.overlap = 4.0;
    Separator::new(CpuNetwork::new(weights))
}

/// Each stem of `separation` worked through to the end, over the track's `frames`.
fn through(
    separation: &mut TrackSeparation,
    separators: &mut [&mut Separator<CpuNetwork>],
    frames: usize,
) -> Vec<Vec<f32>> {
    while !separation.is_done() {
        separation.step(separators, || None).unwrap();
    }
    (0..separation.stems().len()).map(|stem| separation.read(stem, 0..frames).unwrap()).collect()
}

/// The separations kept stopped short, for the tests in this file, one test at a time: they
/// share the folder.
fn kept() -> (PathBuf, std::sync::MutexGuard<'static, ()>) {
    static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let guard = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let dir = std::env::temp_dir().join(format!("prisme-stems-paused-{}", std::process::id()));
    prisme_stems::track::pause_under(dir.clone(), u64::MAX);
    (dir, guard)
}

#[test]
fn a_separation_stopped_short_goes_on_where_it_stopped_and_ends_as_stored_had_it_never() {
    let _kept = kept();
    let dir = folder("resumed");
    let track = dir.join("track.wav");
    let frames = 90_000;
    write_track(&track, 44_100, frames);
    let mut separator = overlapping();
    let separators = &mut [&mut separator];
    let mut never = TrackSeparation::open(separators, &track, "never", None, None).unwrap();
    let whole = through(&mut never, separators, frames);

    let mut stopped = TrackSeparation::open(separators, &track, "stopped", None, None).unwrap();
    while stopped.done() < stopped.chunks() / 2 {
        stopped.step(separators, || None).unwrap();
    }
    let done = stopped.done();
    stopped.pause().unwrap();
    let mut again = TrackSeparation::open(separators, &track, "stopped", None, None).unwrap();
    assert_eq!(again.done(), done, "taken up where it stopped");
    // what was final when it stopped was kept as it is stored: 16-bit, at half its level
    let (step, stored) = (2.0 / 32768.0, |v: f32| v.clamp(-2.0, 32767.0 / 16384.0));
    for (resumed, whole) in through(&mut again, separators, frames).iter().zip(&whole) {
        let off =
            resumed.iter().zip(whole).map(|(a, b)| (stored(*a) - stored(*b)).abs()).fold(0.0_f32, f32::max);
        assert!(off <= step, "{off} off, over a 16-bit step");
    }
}

#[test]
fn a_separation_kept_goes_once_its_track_changed() {
    let (paused, _one) = kept();
    let dir = folder("changed");
    let track = dir.join("track.wav");
    write_track(&track, 44_100, 90_000);
    let mut separator = overlapping();
    let separators = &mut [&mut separator];
    let mut stopped = TrackSeparation::open(separators, &track, "changed", None, None).unwrap();
    stopped.step(separators, || None).unwrap();
    stopped.pause().unwrap();
    let count = || std::fs::read_dir(&paused).map_or(0, |d| d.flatten().count());
    let before = count();
    std::thread::sleep(std::time::Duration::from_millis(20));
    write_track(&track, 44_100, 90_000);
    let again = TrackSeparation::open(separators, &track, "changed", None, None).unwrap();
    assert_eq!(again.done(), 0, "begun again");
    assert_eq!(count(), before - 1, "the one kept gone");
}

//! The file a recording goes into, 24-bit stereo: WAV, or FLAC (lossless, about half the size).
//! Written as the set goes, so that a crash loses a second at most: a WAV file's header kept up
//! to date, a FLAC file's frames whole, its header told the length once it ends (a FLAC file cut
//! short plays all the same).

use crate::preferences::RecordFormat;
use flacenc::bitsink::ByteSink;
use flacenc::component::{BitRepr, StreamInfo};
use flacenc::config;
use flacenc::error::{Verified, Verify};
use flacenc::source::{Context, Fill, FrameBuf};
use hound::{SampleFormat, WavSpec, WavWriter};
use std::fs::File;
use std::io::{self, BufWriter, Seek, SeekFrom, Write};
use std::path::Path;

const CHANNELS: u16 = 2;
const BITS: u16 = 24;
/// A WAV file's sizes are of 32 bits: the audio it takes before they overflow, less room for its
/// header. A FLAC file has no such end.
const WAV_BYTES: u64 = 4_000_000_000;

impl RecordFormat {
    pub fn extension(self) -> &'static str {
        match self {
            RecordFormat::Wav => "wav",
            RecordFormat::Flac => "flac",
        }
    }

    /// The samples a file holds, all channels together, if it has an end.
    pub fn samples_per_file(self) -> Option<u64> {
        let frame = u64::from(CHANNELS);
        match self {
            RecordFormat::Wav => Some(WAV_BYTES / u64::from(BITS / 8) / frame * frame),
            RecordFormat::Flac => None,
        }
    }
}

/// A recording's file being written.
pub enum AudioFile {
    Wav(WavWriter<BufWriter<File>>),
    Flac(Box<FlacFile>),
}

impl AudioFile {
    pub fn create(path: &Path, format: RecordFormat, sample_rate: u32) -> io::Result<Self> {
        Ok(match format {
            RecordFormat::Wav => {
                let spec = WavSpec {
                    channels: CHANNELS,
                    sample_rate,
                    bits_per_sample: BITS,
                    sample_format: SampleFormat::Int,
                };
                AudioFile::Wav(WavWriter::create(path, spec).map_err(from_wav)?)
            }
            RecordFormat::Flac => AudioFile::Flac(Box::new(FlacFile::create(path, sample_rate)?)),
        })
    }

    pub const CHANNELS: u16 = CHANNELS;

    /// Writes `sample` (-1 to 1, past it clipped), the channels in turn.
    pub fn write(&mut self, sample: f32) -> io::Result<()> {
        const FULL: f32 = 8_388_607.0;
        let sample = (sample.clamp(-1.0, 1.0) * FULL).round() as i32;
        match self {
            AudioFile::Wav(wav) => wav.write_sample(sample).map_err(from_wav),
            AudioFile::Flac(flac) => flac.write(sample),
        }
    }

    /// Makes what was written safe on the disk.
    pub fn flush(&mut self) -> io::Result<()> {
        match self {
            AudioFile::Wav(wav) => wav.flush().map_err(from_wav),
            AudioFile::Flac(flac) => flac.out.flush(),
        }
    }

    /// Ends the file, its header telling its length.
    pub fn finalize(self) -> io::Result<()> {
        match self {
            AudioFile::Wav(wav) => wav.finalize().map_err(from_wav),
            AudioFile::Flac(flac) => flac.finalize(),
        }
    }
}

fn from_wav(e: hound::Error) -> io::Error {
    match e {
        hound::Error::IoError(e) => e,
        e => io::Error::other(e.to_string()),
    }
}

fn from_flac(e: impl std::fmt::Debug) -> io::Error {
    io::Error::other(format!("FLAC: {e:?}"))
}

/// A FLAC file written a block at a time: each block encoded into a frame once full.
pub struct FlacFile {
    out: BufWriter<File>,
    encoder: Verified<config::Encoder>,
    info: StreamInfo,
    /// The checksum of every sample, which the header ends with.
    checksum: Context,
    /// The samples of the block being filled, the channels in turn.
    block: Vec<i32>,
    frame: FrameBuf,
    frames: usize,
}

impl FlacFile {
    fn create(path: &Path, sample_rate: u32) -> io::Result<Self> {
        let encoder = config::Encoder::default().into_verified().map_err(from_flac)?;
        let channels = usize::from(CHANNELS);
        let info = StreamInfo::new(sample_rate as usize, channels, usize::from(BITS)).map_err(from_flac)?;
        let block_size = encoder.block_size;
        let mut file = Self {
            out: BufWriter::new(File::create(path)?),
            info,
            checksum: Context::new(usize::from(BITS), channels),
            block: Vec::with_capacity(block_size * channels),
            frame: FrameBuf::with_size(channels, block_size).map_err(from_flac)?,
            frames: 0,
            encoder,
        };
        let header = file.header()?;
        file.out.write_all(&header)?;
        Ok(file)
    }

    fn write(&mut self, sample: i32) -> io::Result<()> {
        self.block.push(sample);
        if self.block.len() == self.block.capacity() {
            self.encode_block()?;
        }
        Ok(())
    }

    fn encode_block(&mut self) -> io::Result<()> {
        self.checksum.fill_interleaved(&self.block).map_err(from_flac)?;
        self.frame.fill_interleaved(&self.block).map_err(from_flac)?;
        let frame = flacenc::encode_fixed_size_frame(&self.encoder, &self.frame, self.frames, &self.info)
            .map_err(from_flac)?;
        self.info.update_frame_info(&frame);
        let mut sink = ByteSink::new();
        frame.write(&mut sink).map_err(from_flac)?;
        self.out.write_all(sink.as_slice())?;
        self.frames += 1;
        self.block.clear();
        Ok(())
    }

    fn finalize(mut self) -> io::Result<()> {
        // the last block, shorter, of whole frames
        self.block.truncate(self.block.len() / usize::from(CHANNELS) * usize::from(CHANNELS));
        if !self.block.is_empty() {
            self.encode_block()?;
        }
        self.info.set_md5_digest(&self.checksum.md5_digest());
        let header = self.header()?;
        self.out.seek(SeekFrom::Start(0))?;
        self.out.write_all(&header)?;
        self.out.flush()
    }

    /// The stream's marker and its information as they stand, as long whatever they say. The
    /// blocks are told all of the encoder's size: the shorter last one does not count (the
    /// specification leaves it out of the minimum, and decoders take a stream whose minimum and
    /// maximum differ for one of blocks of any size); the frames' sizes are told once known.
    fn header(&self) -> io::Result<Vec<u8>> {
        let stream = flacenc::component::Stream::with_stream_info(self.info.clone());
        let mut sink = ByteSink::new();
        stream.write(&mut sink).map_err(from_flac)?;
        let mut header = sink.as_slice().to_vec();
        let block = (self.encoder.block_size as u16).to_be_bytes();
        header[8..12].copy_from_slice(&[block[0], block[1], block[0], block[1]]);
        if self.frames == 0 {
            header[12..18].fill(0);
        }
        Ok(header)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use symphonia::core::audio::SampleBuffer;
    use symphonia::core::formats::FormatOptions;
    use symphonia::core::io::MediaSourceStream;
    use symphonia::core::meta::MetadataOptions;
    use symphonia::core::probe::Hint;

    /// The samples of the FLAC file at `path`, decoded, and its length as its header tells it.
    fn decoded(path: &Path) -> (Vec<f32>, Option<u64>) {
        let source = MediaSourceStream::new(Box::new(File::open(path).unwrap()), Default::default());
        let mut hint = Hint::new();
        hint.with_extension("flac");
        let probed = symphonia::default::get_probe()
            .format(&hint, source, &FormatOptions::default(), &MetadataOptions::default())
            .unwrap();
        let mut format = probed.format;
        let track = format.default_track().unwrap();
        let length = track.codec_params.n_frames;
        let mut decoder =
            symphonia::default::get_codecs().make(&track.codec_params, &Default::default()).unwrap();
        let mut samples = Vec::new();
        while let Ok(packet) = format.next_packet() {
            let audio = decoder.decode(&packet).unwrap();
            let mut buffer = SampleBuffer::<f32>::new(audio.capacity() as u64, *audio.spec());
            buffer.copy_interleaved_ref(audio);
            samples.extend_from_slice(buffer.samples());
        }
        (samples, length)
    }

    fn tone(frames: usize) -> Vec<f32> {
        (0..frames * 2)
            .map(|i| ((i / 2) as f32 * 0.05).sin() * if i % 2 == 0 { 0.5 } else { -0.25 })
            .collect()
    }

    #[test]
    fn a_flac_recording_plays_back_what_was_recorded_with_its_length() {
        let path = std::env::temp_dir().join(format!("prisme-flac-{}.flac", std::process::id()));
        let recorded = tone(10_000);
        let mut file = AudioFile::create(&path, RecordFormat::Flac, 48_000).unwrap();
        for &sample in &recorded {
            file.write(sample).unwrap();
        }
        file.finalize().unwrap();
        let (played, length) = decoded(&path);
        assert_eq!(length, Some(10_000), "the header tells the whole length");
        assert_eq!(played.len(), recorded.len());
        let worst = recorded.iter().zip(&played).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
        assert!(worst < 1e-6, "24 bits lose nothing heard: {worst}");
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn a_flac_recording_cut_short_plays_up_to_its_last_frame() {
        let path = std::env::temp_dir().join(format!("prisme-flac-cut-{}.flac", std::process::id()));
        let mut file = AudioFile::create(&path, RecordFormat::Flac, 48_000).unwrap();
        for &sample in &tone(10_000) {
            file.write(sample).unwrap();
        }
        // the app stops here: never finalized
        file.flush().unwrap();
        drop(file);
        let (played, length) = decoded(&path);
        assert_eq!(length, None, "a length the header does not know");
        assert_eq!(played.len(), 8192 * 2, "the whole frames written");
        std::fs::remove_file(path).unwrap();
    }
}

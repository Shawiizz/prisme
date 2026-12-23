//! Windows' audio with the sound card held alone (exclusive mode): Prisme writes straight into
//! the card's buffer, a period at a time, as the card asks for it, without the system's mixer
//! and the 10 ms it adds. The other applications have no sound on the card meanwhile.
//!
//! COM's objects stay on the thread that made them: each side of the card is opened on its own
//! audio thread, which tells back how before it is given what it runs with.

use crate::devices::{device_ref, find, Backend, DeviceKind, DeviceRef};
use crate::stream::{pusher, Renderer, RunningStream, StreamFormat, StreamSettings, StreamStats, Streams};
use crate::windows_cards::{endpoint_of, mm_device, Com};
use crate::{AudioCallback, AudioError};
use std::sync::atomic::Ordering;
use std::sync::{mpsc, Arc};
use std::thread::{self, JoinHandle};
use tracing::warn;
use windows::core::{w, HRESULT};
use windows::Win32::Foundation::{CloseHandle, HANDLE, S_OK, WAIT_OBJECT_0};
use windows::Win32::Media::Audio::{
    IAudioCaptureClient, IAudioClient, IAudioRenderClient, AUDCLNT_BUFFERFLAGS_SILENT,
    AUDCLNT_E_BUFFER_SIZE_NOT_ALIGNED, AUDCLNT_E_DEVICE_INVALIDATED, AUDCLNT_E_DEVICE_IN_USE,
    AUDCLNT_E_EXCLUSIVE_MODE_NOT_ALLOWED, AUDCLNT_SHAREMODE_EXCLUSIVE, AUDCLNT_STREAMFLAGS_EVENTCALLBACK,
    WAVEFORMATEX, WAVEFORMATEXTENSIBLE, WAVEFORMATEXTENSIBLE_0,
};
use windows::Win32::Media::KernelStreaming::{KSDATAFORMAT_SUBTYPE_PCM, WAVE_FORMAT_EXTENSIBLE};
use windows::Win32::Media::Multimedia::KSDATAFORMAT_SUBTYPE_IEEE_FLOAT;
use windows::Win32::System::Com::{CoTaskMemFree, CLSCTX_ALL};
use windows::Win32::System::Threading::{
    AvRevertMmThreadCharacteristics, AvSetMmThreadCharacteristicsW, CreateEventW, SetEvent,
    WaitForMultipleObjects,
};

/// The longest period offered (frames).
const LONGEST_PERIOD: u32 = 4096;

/// How long a card may go without asking for a period before it is taken for gone (ms).
const SILENT_FOR_MS: u32 = 2000;

/// The periods a device held alone takes (frames): from its shortest.
pub(crate) fn periods(id: &str) -> Option<(u32, u32)> {
    let _com = Com::enter();
    let client = activate(endpoint_of(id))?;
    let rate = mix_format(&client).ok()?.rate;
    let mut shortest = 0;
    // SAFETY: the client is alive, and the period written into a local
    unsafe { client.GetDevicePeriod(None, Some(&mut shortest)) }.ok()?;
    Some((frames_of(shortest, rate), LONGEST_PERIOD))
}

/// Whether `device` opens alone now, tried and closed at once.
pub(crate) fn opens(device: &cpal::Device) -> bool {
    let Some(device) = device_ref(device) else { return false };
    let _com = Com::enter();
    Side::open(&device, None, None).is_ok()
}

/// Opens the output of `settings` alone, and its input if any, and starts calling the callback
/// `make_callback` builds for their format.
pub(crate) fn start<C: AudioCallback>(
    settings: &StreamSettings,
    mut make_callback: impl FnMut(StreamFormat) -> C,
) -> Result<RunningStream, AudioError> {
    start_with(settings, InputRate::Outputs, |format, input, stats| {
        let Some(input) = input else {
            return (Renderer::new(make_callback(format), None, format, stats.clone()), None);
        };
        let (tx, ring) = rtrb::RingBuffer::<f32>::new(input.rate as usize * input.channels / 2);
        // the input comes a period at a time on its own events, out of step with the output's
        let period = input.frames as usize;
        let renderer = Renderer::new(make_callback(format), Some(ring), format, stats.clone())
            .input_cushion(period, 2 * period);
        (renderer, Some(Box::new(pusher(tx, input.channels, stats.clone()))))
    })
}

/// The rate an input held alone is opened at: its output's, or its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum InputRate {
    Outputs,
    Own,
}

/// Whether the input of `settings` takes the rate of its output, both held alone; `None` if Windows
/// does not tell. They are asked, not opened.
pub(crate) fn input_follows(settings: &StreamSettings) -> Option<bool> {
    let _com = Com::enter();
    let client = |kind, device: &Option<DeviceRef>| {
        let device = device_ref(&find(Backend::WasapiExclusive, kind, device.as_ref()).ok()?)?;
        activate(endpoint_of(&device.id))
    };
    let rate = mix_format(&client(DeviceKind::Output, &settings.output_device)?).ok()?.rate;
    let input = client(DeviceKind::Input, &settings.input_device)?;
    let mix = mix_format(&input).ok()?;
    Some(taken(&input, Format { rate, ..mix }).ok()?.is_some())
}

/// What an input brings goes there, a period at a time.
type Push = Box<dyn FnMut(&[f32]) + Send>;

/// Opens the output of `settings` alone, and its input if any at `input_rate`, and starts them on
/// what `join` makes for their format: what the output plays, and where what the input brings goes.
pub(crate) fn start_with<C: AudioCallback>(
    settings: &StreamSettings,
    input_rate: InputRate,
    join: impl FnOnce(StreamFormat, Option<Opened>, &Arc<StreamStats>) -> (Renderer<C>, Option<Push>),
) -> Result<RunningStream, AudioError> {
    let output_device =
        device_ref(&find(Backend::WasapiExclusive, DeviceKind::Output, settings.output_device.as_ref())?)
            .ok_or(AudioError::NoOutputDevice)?;
    let input_device = match settings.input_device.as_ref() {
        Some(wanted) => Some(
            device_ref(&find(Backend::WasapiExclusive, DeviceKind::Input, Some(wanted))?)
                .ok_or_else(|| AudioError::DeviceNotFound(wanted.name.clone()))?,
        ),
        None => None,
    };
    let stop = Arc::new(Event::new(Reset::Never)?);
    let stats = Arc::new(StreamStats::default());
    let period = settings.buffer_frames;

    let (output, play, output_thread) = {
        let (device, stop, stats) = (output_device.clone(), stop.clone(), stats.clone());
        open_on_its_thread(
            "prisme-audio-out",
            move || Side::open(&device, None, period),
            move |side, renderer: Renderer<C>| side.render(renderer, &stop, &stats),
        )?
    };
    let input = match input_device {
        Some(device) => {
            let (stop, stats) = (stop.clone(), stats.clone());
            let rate = (input_rate == InputRate::Outputs).then_some(output.rate);
            let opened = open_on_its_thread(
                "prisme-audio-in",
                move || Side::open(&device, rate, period),
                move |side, push: Push| side.capture(push, &stop, &stats),
            );
            match opened {
                Ok(opened) => Some(opened),
                Err(e) => {
                    drop(play);
                    let _ = output_thread.join();
                    return Err(e);
                }
            }
        }
        None => None,
    };

    let format = StreamFormat {
        sample_rate: output.rate,
        input_channels: input.as_ref().map_or(0, |(opened, ..)| opened.channels),
        output_channels: output.channels,
        buffer_frames: Some(output.frames),
    };
    let (renderer, push) = join(format, input.as_ref().map(|(opened, ..)| *opened), &stats);
    let mut threads = vec![output_thread];
    if let Some((_, capture, thread)) = input {
        // a side that ended has nothing to run: the stream stops on the error it told
        if let Some(push) = push {
            let _ = capture.send(push);
        }
        threads.push(thread);
    }
    let _ = play.send(renderer);
    Ok(RunningStream::new(
        Streams::Exclusive { _card: Running { stop, threads } },
        format,
        stats,
        output_device,
    ))
}

/// The sides of a card playing. Dropped, they stop.
pub(crate) struct Running {
    stop: Arc<Event>,
    threads: Vec<JoinHandle<()>>,
}

impl Drop for Running {
    fn drop(&mut self) {
        self.stop.set();
        for thread in self.threads.drain(..) {
            let _ = thread.join();
        }
    }
}

/// What a side opened runs at.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Opened {
    pub(crate) rate: u32,
    pub(crate) channels: usize,
    /// Its period.
    pub(crate) frames: u32,
}

/// Opens a side of a card with `open` on a thread of its own, and once told how, runs it there
/// with what is sent next (nothing sent, the thread ends).
fn open_on_its_thread<T: Send + 'static>(
    name: &str,
    open: impl FnOnce() -> Result<Side, AudioError> + Send + 'static,
    run: impl FnOnce(Side, T) + Send + 'static,
) -> Result<(Opened, mpsc::Sender<T>, JoinHandle<()>), AudioError> {
    let (told, opened) = mpsc::channel();
    let (give, given) = mpsc::channel::<T>();
    let thread = thread::Builder::new()
        .name(name.to_owned())
        .spawn(move || {
            let _com = Com::enter();
            let side = match open() {
                Ok(side) => side,
                Err(e) => return drop(told.send(Err(e))),
            };
            let _ = told.send(Ok(Opened {
                rate: side.format.rate,
                channels: usize::from(side.format.channels),
                frames: side.frames,
            }));
            if let Ok(with) = given.recv() {
                run(side, with);
            }
        })
        .map_err(|e| AudioError::Wasapi(e.to_string()))?;
    match opened.recv() {
        Ok(Ok(opened)) => Ok((opened, give, thread)),
        Ok(Err(e)) => {
            let _ = thread.join();
            Err(e)
        }
        Err(_) => {
            let _ = thread.join();
            Err(AudioError::Wasapi("the audio thread ended".into()))
        }
    }
}

/// A side of a card, opened alone and asking for its periods on `event`.
struct Side {
    client: IAudioClient,
    format: Format,
    /// The period, all of the card's buffer.
    frames: u32,
    event: Event,
}

impl Side {
    /// Opens `device` alone at `rate` (its own without) with a period as near `period` as it
    /// takes (its own without), in the finest sample format it takes.
    fn open(device: &DeviceRef, rate: Option<u32>, period: Option<u32>) -> Result<Self, AudioError> {
        let name = device.name.as_str();
        let endpoint = endpoint_of(&device.id);
        let failed = |e: windows::core::Error| failure(name, e.code());
        let client = activate(endpoint).ok_or_else(|| AudioError::DeviceNotFound(name.to_owned()))?;
        let mix = mix_format(&client).map_err(failed)?;
        let rate = rate.unwrap_or(mix.rate);
        let taken = taken(&client, Format { rate, ..mix }).map_err(|code| failure(name, code))?;
        let format = taken.ok_or_else(|| match rate == mix.rate {
            true => AudioError::Wasapi(format!("{name} takes none of the sample formats offered alone")),
            false => AudioError::SampleRateMismatch { input: mix.rate, output: rate },
        })?;

        let (mut usual, mut shortest) = (0, 0);
        // SAFETY: the client is alive, and the periods written into locals
        unsafe { client.GetDevicePeriod(Some(&mut usual), Some(&mut shortest)) }.map_err(failed)?;
        let wanted = period.map_or(usual, |frames| duration_of(frames, rate)).max(shortest);
        let client = match initialize(&client, &format, wanted) {
            // the card takes another period near it: the one it told, on a client anew
            Err(e) if e.code() == AUDCLNT_E_BUFFER_SIZE_NOT_ALIGNED => {
                // SAFETY: the client is alive
                let frames = unsafe { client.GetBufferSize() }.map_err(failed)?;
                let again = activate(endpoint).ok_or_else(|| AudioError::DeviceNotFound(name.to_owned()))?;
                initialize(&again, &format, duration_of(frames, rate)).map_err(failed)?;
                again
            }
            Err(e) => return Err(failed(e)),
            Ok(()) => client,
        };
        let event = Event::new(Reset::OnceWaited)?;
        // SAFETY: the client is initialized, the event lives as long as the side
        let frames = unsafe {
            client.SetEventHandle(event.0).map_err(failed)?;
            client.GetBufferSize().map_err(failed)?
        };
        Ok(Self { client, format, frames, event })
    }

    /// Plays: each period the card asks for, rendered by `renderer`, until `stop`.
    fn render<C: AudioCallback>(self, mut renderer: Renderer<C>, stop: &Event, stats: &StreamStats) {
        let frames = self.frames as usize;
        let mut rendered = vec![0.0f32; frames * usize::from(self.format.channels)];
        let bytes = frames * self.format.block();
        // SAFETY: the buffer the card gives is `bytes` long, written before it is released
        let played = unsafe {
            (|| {
                let card: IAudioRenderClient = self.client.GetService()?;
                // a period of silence ahead: the first event asks for the next one
                card.GetBuffer(self.frames)?;
                card.ReleaseBuffer(self.frames, AUDCLNT_BUFFERFLAGS_SILENT.0 as u32)?;
                let _pro_audio = ProAudio::enter();
                self.client.Start()?;
                while self.wait(stop)? {
                    let buffer = card.GetBuffer(self.frames)?;
                    renderer.render(&mut rendered);
                    self.format.sample.write(&rendered, std::slice::from_raw_parts_mut(buffer, bytes));
                    card.ReleaseBuffer(self.frames, 0)?;
                }
                self.client.Stop()
            })()
        };
        if let Err(e) = played {
            lost(stats, "output", e);
        }
    }

    /// Records: what the card brings each period given to `push`, until `stop`.
    fn capture(self, mut push: Push, stop: &Event, stats: &StreamStats) {
        let channels = usize::from(self.format.channels);
        let block = self.format.block();
        let mut read = vec![0.0f32; self.frames as usize * channels];
        // SAFETY: the buffer the card gives holds `frames` frames, read before it is released
        let recorded = unsafe {
            (|| {
                let card: IAudioCaptureClient = self.client.GetService()?;
                let _pro_audio = ProAudio::enter();
                self.client.Start()?;
                // a period each event, read once: read again, the card gives the same one
                while self.wait(stop)? {
                    let (mut buffer, mut frames, mut flags) = (std::ptr::null_mut(), 0, 0);
                    card.GetBuffer(&mut buffer, &mut frames, &mut flags, None, None)?;
                    if frames == 0 {
                        continue;
                    }
                    let silent = flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0;
                    let bytes = std::slice::from_raw_parts(buffer, frames as usize * block);
                    for part in bytes.chunks(read.len() / channels * block) {
                        let samples = &mut read[..part.len() / block * channels];
                        match silent {
                            true => samples.fill(0.0),
                            false => self.format.sample.read(part, samples),
                        }
                        push(samples);
                    }
                    card.ReleaseBuffer(frames)?;
                }
                self.client.Stop()
            })()
        };
        if let Err(e) = recorded {
            lost(stats, "input", e);
        }
    }

    /// Waits for the card to ask for a period: false once `stop` is set, an error when the card
    /// stopped asking.
    fn wait(&self, stop: &Event) -> windows::core::Result<bool> {
        // SAFETY: both events live as long as the side
        match unsafe { WaitForMultipleObjects(&[stop.0, self.event.0], false, SILENT_FOR_MS) } {
            WAIT_OBJECT_0 => Ok(false),
            asked if asked.0 == WAIT_OBJECT_0.0 + 1 => Ok(true),
            _ => Err(AUDCLNT_E_DEVICE_INVALIDATED.into()),
        }
    }
}

/// The side stopped on `e`: the card went away, or its format changed. The stream is restarted.
fn lost(stats: &StreamStats, side: &str, e: windows::core::Error) {
    warn!("the {side} held alone stopped: {e}");
    stats.device_lost.store(true, Ordering::Relaxed);
}

/// What Windows refused, for `device`, as said.
fn failure(device: &str, code: HRESULT) -> AudioError {
    match code {
        code if code == AUDCLNT_E_DEVICE_IN_USE => AudioError::DeviceHeld(device.to_owned()),
        code if code == AUDCLNT_E_EXCLUSIVE_MODE_NOT_ALLOWED => {
            AudioError::ExclusiveRefused(device.to_owned())
        }
        code if code == AUDCLNT_E_DEVICE_INVALIDATED => AudioError::DeviceNotFound(device.to_owned()),
        code => AudioError::Wasapi(format!("{device}: {}", windows::core::Error::from(code).message())),
    }
}

/// `format` with the finest samples `client` takes alone; `None` if it takes none, an error if
/// Windows lets nobody hold it.
fn taken(client: &IAudioClient, format: Format) -> Result<Option<Format>, HRESULT> {
    for sample in Sample::OFFERED {
        let format = Format { sample, ..format };
        // SAFETY: the format is alive for the call, and no closest match is asked for
        match unsafe { client.IsFormatSupported(AUDCLNT_SHAREMODE_EXCLUSIVE, format.wave().as_ptr(), None) } {
            S_OK => return Ok(Some(format)),
            code if code == AUDCLNT_E_EXCLUSIVE_MODE_NOT_ALLOWED => return Err(code),
            _ => {}
        }
    }
    Ok(None)
}

fn activate(endpoint: &str) -> Option<IAudioClient> {
    // SAFETY: COM is entered on this thread
    unsafe { mm_device(endpoint)?.Activate(CLSCTX_ALL, None) }.ok()
}

fn initialize(client: &IAudioClient, format: &Format, period: i64) -> windows::core::Result<()> {
    // SAFETY: the format is alive for the call; in exclusive mode the buffer is the period
    unsafe {
        client.Initialize(
            AUDCLNT_SHAREMODE_EXCLUSIVE,
            AUDCLNT_STREAMFLAGS_EVENTCALLBACK,
            period,
            period,
            format.wave().as_ptr(),
            None,
        )
    }
}

/// The format the system mixes the device in: its channels, their speakers, its rate.
fn mix_format(client: &IAudioClient) -> windows::core::Result<Format> {
    // SAFETY: the format the client returns is read where it lies, its size told by its tag,
    // then freed
    unsafe {
        let mix = client.GetMixFormat()?;
        let head = std::ptr::read_unaligned(mix);
        let speakers = match u32::from(head.wFormatTag) == WAVE_FORMAT_EXTENSIBLE {
            true => std::ptr::read_unaligned(mix.cast::<WAVEFORMATEXTENSIBLE>()).dwChannelMask,
            false => 0,
        };
        CoTaskMemFree(Some(mix.cast()));
        Ok(Format { sample: Sample::F32, channels: head.nChannels, rate: head.nSamplesPerSec, speakers })
    }
}

/// `frames` at `rate`, in the hundreds of nanoseconds Windows counts in.
fn duration_of(frames: u32, rate: u32) -> i64 {
    ((u64::from(frames) * 10_000_000 + u64::from(rate) / 2) / u64::from(rate)) as i64
}

/// The frames `duration` (in hundreds of nanoseconds) holds at `rate`.
fn frames_of(duration: i64, rate: u32) -> u32 {
    ((duration.max(0) as u64 * u64::from(rate) + 5_000_000) / 10_000_000) as u32
}

/// How a side's samples lie in the card's buffer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Format {
    sample: Sample,
    channels: u16,
    rate: u32,
    /// The speakers of the channels, as the system mixes them (none said: 0).
    speakers: u32,
}

impl Format {
    /// The bytes of a frame.
    fn block(self) -> usize {
        usize::from(self.channels) * self.sample.bytes()
    }

    fn wave(self) -> Wave {
        let bytes = self.sample.bytes() as u16;
        let block = self.channels * bytes;
        Wave(WAVEFORMATEXTENSIBLE {
            Format: WAVEFORMATEX {
                wFormatTag: WAVE_FORMAT_EXTENSIBLE as u16,
                nChannels: self.channels,
                nSamplesPerSec: self.rate,
                nAvgBytesPerSec: self.rate * u32::from(block),
                nBlockAlign: block,
                wBitsPerSample: bytes * 8,
                cbSize: (size_of::<WAVEFORMATEXTENSIBLE>() - size_of::<WAVEFORMATEX>()) as u16,
            },
            Samples: WAVEFORMATEXTENSIBLE_0 { wValidBitsPerSample: self.sample.valid_bits() },
            dwChannelMask: self.speakers,
            SubFormat: match self.sample {
                Sample::F32 => KSDATAFORMAT_SUBTYPE_IEEE_FLOAT,
                _ => KSDATAFORMAT_SUBTYPE_PCM,
            },
        })
    }
}

/// A format as Windows reads it.
struct Wave(WAVEFORMATEXTENSIBLE);

impl Wave {
    fn as_ptr(&self) -> *const WAVEFORMATEX {
        (&self.0 as *const WAVEFORMATEXTENSIBLE).cast()
    }
}

/// The samples a card takes alone, the system converting none.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Sample {
    F32,
    I32,
    /// 24 bits at the top of 32.
    I24In32,
    /// 24 bits in 3 bytes.
    I24,
    I16,
}

impl Sample {
    /// In the order they are offered to a card: the finest first.
    const OFFERED: [Sample; 5] = [Sample::F32, Sample::I32, Sample::I24In32, Sample::I24, Sample::I16];

    fn bytes(self) -> usize {
        match self {
            Sample::F32 | Sample::I32 | Sample::I24In32 => 4,
            Sample::I24 => 3,
            Sample::I16 => 2,
        }
    }

    fn valid_bits(self) -> u16 {
        match self {
            Sample::F32 | Sample::I32 => 32,
            Sample::I24In32 | Sample::I24 => 24,
            Sample::I16 => 16,
        }
    }

    /// `from` written into `into`, as many samples as it has room for.
    fn write(self, from: &[f32], into: &mut [u8]) {
        let scaled = |s: f32, full: f64| (f64::from(s.clamp(-1.0, 1.0)) * full).round() as i32;
        let into = into.chunks_exact_mut(self.bytes());
        match self {
            Sample::F32 => from.iter().zip(into).for_each(|(s, to)| to.copy_from_slice(&s.to_le_bytes())),
            Sample::I32 | Sample::I24In32 => from
                .iter()
                .zip(into)
                .for_each(|(&s, to)| to.copy_from_slice(&scaled(s, f64::from(i32::MAX)).to_le_bytes())),
            Sample::I24 => from
                .iter()
                .zip(into)
                .for_each(|(&s, to)| to.copy_from_slice(&scaled(s, 8_388_607.0).to_le_bytes()[..3])),
            Sample::I16 => from
                .iter()
                .zip(into)
                .for_each(|(&s, to)| to.copy_from_slice(&(scaled(s, 32_767.0) as i16).to_le_bytes())),
        }
    }

    /// `from` read into `into`, as many samples as it holds.
    fn read(self, from: &[u8], into: &mut [f32]) {
        let from = from.chunks_exact(self.bytes());
        let full = 2_147_483_648.0;
        match self {
            Sample::F32 => into
                .iter_mut()
                .zip(from)
                .for_each(|(to, b)| *to = f32::from_le_bytes([b[0], b[1], b[2], b[3]])),
            Sample::I32 | Sample::I24In32 => into
                .iter_mut()
                .zip(from)
                .for_each(|(to, b)| *to = i32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f32 / full),
            // the three bytes at the top of an i32 keep their sign
            Sample::I24 => into
                .iter_mut()
                .zip(from)
                .for_each(|(to, b)| *to = i32::from_le_bytes([0, b[0], b[1], b[2]]) as f32 / full),
            Sample::I16 => into
                .iter_mut()
                .zip(from)
                .for_each(|(to, b)| *to = f32::from(i16::from_le_bytes([b[0], b[1]])) / 32_768.0),
        }
    }
}

/// When an event set is unset again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Reset {
    /// As a thread waiting for it goes on: each time the card asks, one period.
    OnceWaited,
    /// Never: every thread waiting for it goes on (the stop, for both sides).
    Never,
}

/// An event of Windows, closed when dropped.
struct Event(HANDLE);

// SAFETY: an event's handle is used from any thread
unsafe impl Send for Event {}
unsafe impl Sync for Event {}

impl Event {
    fn new(reset: Reset) -> Result<Self, AudioError> {
        // SAFETY: an unnamed event, closed in drop
        unsafe { CreateEventW(None, reset == Reset::Never, false, None) }
            .map(Self)
            .map_err(|e| AudioError::Wasapi(e.message()))
    }

    fn set(&self) {
        // SAFETY: the handle is open as long as self
        let _ = unsafe { SetEvent(self.0) };
    }
}

impl Drop for Event {
    fn drop(&mut self) {
        // SAFETY: opened in `new`, closed once
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// The thread scheduled as Windows schedules professional audio, for the time it lives.
struct ProAudio(Option<HANDLE>);

impl ProAudio {
    fn enter() -> Self {
        let mut task = 0;
        // SAFETY: the task's name is a terminated wide string; reverted in drop
        Self(unsafe { AvSetMmThreadCharacteristicsW(w!("Pro Audio"), &mut task) }.ok())
    }
}

impl Drop for ProAudio {
    fn drop(&mut self) {
        if let Some(task) = self.0 {
            // SAFETY: entered by `enter` on this same thread
            let _ = unsafe { AvRevertMmThreadCharacteristics(task) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_sample_format_reads_back_what_was_written() {
        let samples = [0.0, 0.5, -0.5, 0.999, -1.0, 0.123_456];
        for sample in Sample::OFFERED {
            let mut bytes = vec![0u8; samples.len() * sample.bytes()];
            sample.write(&samples, &mut bytes);
            let mut back = [0.0f32; 6];
            sample.read(&bytes, &mut back);
            let step = 4.0 / 2f32.powi(i32::from(sample.valid_bits()).min(24));
            for (written, read) in samples.iter().zip(back) {
                assert!((written - read).abs() <= step, "{sample:?}: {written} read as {read}");
            }
        }
    }

    #[test]
    fn what_goes_past_full_scale_is_clipped() {
        for sample in [Sample::I32, Sample::I24, Sample::I16] {
            let mut bytes = vec![0u8; 2 * sample.bytes()];
            sample.write(&[1.5, -1.5], &mut bytes);
            let mut back = [0.0f32; 2];
            sample.read(&bytes, &mut back);
            assert!(back[0] > 0.999 && back[1] < -0.999, "{sample:?}: {back:?}");
        }
    }

    #[test]
    fn periods_go_from_frames_to_windows_durations_and_back() {
        assert_eq!(duration_of(480, 48_000), 100_000);
        assert_eq!(frames_of(100_000, 48_000), 480);
        assert_eq!(frames_of(30_000, 44_100), 132);
        for frames in [64, 128, 144, 256, 441, 512] {
            assert_eq!(frames_of(duration_of(frames, 44_100), 44_100), frames);
        }
    }

    #[test]
    fn a_format_tells_windows_its_size_and_speakers() {
        let format = Format { sample: Sample::I24, channels: 4, rate: 48_000, speakers: 0x33 };
        let wave = format.wave().0;
        let head = wave.Format;
        assert_eq!({ head.nBlockAlign }, 12);
        assert_eq!({ head.nAvgBytesPerSec }, 576_000);
        assert_eq!({ head.cbSize }, 22);
        assert_eq!({ wave.dwChannelMask }, 0x33);
        // SAFETY: the union is written as the valid bits
        assert_eq!(unsafe { wave.Samples.wValidBitsPerSample }, 24);
    }
}

//! Opening the devices of several: each beside the main one on a stream of its own, at the main
//! one's rate or its own, joined to the main one's callback by a bridge.

use super::aggregate::{Aggregate, Input, Output, Parts};
use super::plan::{self, Found, Offer, Placed};
#[cfg(any(windows, test))]
use super::Side;
use super::{Endpoint, Link, MultiFormat, MultiSettings, Running, RunningMulti};
use crate::bridge::{bridge, Clock, LinkStats, Reader, Spec, Writer};
use crate::devices::{configs, device_ref, drivers, find, same_card, Backend, DeviceKind, DeviceRef};
use crate::formats::{input_stream, output_stream};
use crate::stream::{
    error_handler, open_input_with, same_driver, supported_buffer, Renderer, StreamFormat, StreamSettings,
    StreamStats,
};
#[cfg(windows)]
use crate::wasapi_exclusive::{self, InputRate};
use crate::{AudioCallback, AudioError};
use cpal::traits::{DeviceTrait, StreamTrait};
use std::sync::Arc;
use tracing::{info, warn};

/// An endpoint found, what it offers, and the rate it is opened at.
struct Resolved {
    backend: Backend,
    device: cpal::Device,
    reference: DeviceRef,
    offer: Offer,
    rate: u32,
    buffer_frames: Option<u32>,
}

impl Resolved {
    fn placed(&self) -> Placed<'_> {
        (self.backend, &self.reference, &self.offer)
    }
}

/// What the side `kind` of `device` offers.
fn offer_of(device: &cpal::Device, kind: DeviceKind) -> Result<Offer, AudioError> {
    let ranges = match kind {
        DeviceKind::Output => device.supported_output_configs().map(Iterator::collect),
        DeviceKind::Input => device.supported_input_configs().map(Iterator::collect),
    };
    Ok(Offer { configs: configs(device, kind)?, ranges: ranges.unwrap_or_default() })
}

fn resolve(endpoint: &Endpoint, kind: DeviceKind, outputs: &[Resolved]) -> Result<Resolved, AudioError> {
    let shares = match kind {
        DeviceKind::Input => outputs.iter().position(|out| {
            out.backend == endpoint.backend
                && same_driver(endpoint.backend, &out.reference, endpoint.device.as_ref())
        }),
        DeviceKind::Output => None,
    };
    let device = match shares {
        Some(n) => outputs[n].device.clone(),
        None => find(endpoint.backend, kind, endpoint.device.as_ref())?,
    };
    let wanted = || endpoint.device.as_ref().map_or_else(|| "default device".to_owned(), |d| d.name.clone());
    let reference = device_ref(&device).ok_or_else(|| AudioError::DeviceNotFound(wanted()))?;
    let offer = offer_of(&device, kind)?;
    Ok(Resolved {
        backend: endpoint.backend,
        device,
        reference,
        rate: offer.rate(),
        offer,
        buffer_frames: endpoint.buffer_frames,
    })
}

/// The devices found, to open.
struct World {
    outputs: Vec<Resolved>,
    inputs: Vec<Resolved>,
    /// The input the main output reads as its own: of its card, on its clock.
    native: Option<usize>,
}

pub(super) fn start<C: AudioCallback>(
    settings: &MultiSettings,
    mut make_callback: impl FnMut(&MultiFormat) -> C,
) -> Result<RunningMulti, AudioError> {
    let _drivers = drivers();
    let mut outputs = Vec::new();
    for endpoint in &settings.outputs {
        let found = resolve(endpoint, DeviceKind::Output, &outputs)?;
        outputs.push(found);
    }
    let mut inputs = settings
        .inputs
        .iter()
        .map(|endpoint| resolve(endpoint, DeviceKind::Input, &outputs))
        .collect::<Result<Vec<_>, _>>()?;

    let all = || {
        outputs.iter().map(|r| (DeviceKind::Output, r)).chain(inputs.iter().map(|r| (DeviceKind::Input, r)))
    };
    let found: Vec<Found> = all()
        .map(|(kind, r)| Found {
            backend: r.backend,
            kind,
            id: r.reference.id.clone(),
            name: r.reference.name.clone(),
        })
        .collect();
    plan::check_found(&found)?;
    let placed: Vec<Placed> = inputs.iter().map(Resolved::placed).collect();
    let native = plan::native_input(outputs[0].placed(), &placed, same_card);
    let rate = native.map_or_else(|| outputs[0].offer.rate(), |(_, rate)| rate);
    for device in outputs.iter_mut().chain(&mut inputs) {
        device.rate = device.offer.beside(rate);
    }

    let main = &outputs[0];
    info!(
        "{} outputs and {} inputs at {} Hz, led by {}",
        outputs.len(),
        inputs.len(),
        main.rate,
        main.reference.name
    );
    for other in outputs.iter().chain(&inputs).filter(|other| other.rate != main.rate) {
        info!("{} runs at {} Hz: its sound is converted", other.reference.name, other.rate);
    }
    let world = World { outputs, inputs, native: native.map(|(n, _)| n) };
    let mut tried = world.main().offer.at(world.main().rate).into_iter().peekable();
    loop {
        let config = tried.next().ok_or(AudioError::NoOutputDevice)?;
        match world.run(config, &mut make_callback) {
            Err(e) if tried.peek().is_some() => {
                warn!("output refused with all its channels ({e}): trying fewer")
            }
            done => return done,
        }
    }
}

/// Whether the output and the input of `card` can run at one rate, which is then the input's (see
/// [`plan::shared_rate`]), or, held alone, the output's: they are asked, not opened. One that does
/// not tell is left to [`crate::start`], which says what is wrong with it.
pub(super) fn one_rate(card: &StreamSettings) -> bool {
    let _drivers = drivers();
    #[cfg(windows)]
    if card.backend == Backend::WasapiExclusive {
        return wasapi_exclusive::input_follows(card).unwrap_or(true);
    }
    let offer = |kind, device: &Option<DeviceRef>| {
        offer_of(&find(card.backend, kind, device.as_ref()).ok()?, kind).ok()
    };
    let output = offer(DeviceKind::Output, &card.output_device);
    output
        .zip(offer(DeviceKind::Input, &card.input_device))
        .is_none_or(|(output, input)| plan::shared_rate(&output, &input).is_some())
}

/// Starts a card held alone whose input does not take the rate of its output: each side at its own.
#[cfg(windows)]
pub(super) fn start_held<C: AudioCallback>(
    card: &StreamSettings,
    mut make_callback: impl FnMut(&MultiFormat) -> C,
) -> Result<RunningMulti, AudioError> {
    let _drivers = drivers();
    let mut link = None;
    let stream = wasapi_exclusive::start_with(card, InputRate::Own, |format, input, stats| {
        let sample_rate = input.map_or(format.sample_rate, |input| input.rate);
        let callback = make_callback(&MultiFormat::of(format));
        let clock = Clock::start();
        let (renderer, mut writer, stats) = bridged(callback, format, sample_rate, clock, stats);
        let device = card.input_device.clone();
        link = device.map(|device| Link { device, kind: DeviceKind::Input, sample_rate, stats });
        (renderer, Some(Box::new(move |frames: &[f32]| writer.write(frames, clock.now()))))
    })?;
    let mut running = RunningMulti::of(stream, card);
    running.links.extend(link);
    Ok(running)
}

/// A card's two sides joined by a bridge, its input at `input_rate`: what its output, in `format`,
/// plays, where what its input brings is written, and how the bridge is doing.
#[cfg(any(windows, test))]
pub(super) fn bridged<C: AudioCallback>(
    callback: C,
    format: StreamFormat,
    input_rate: u32,
    clock: Clock,
    stats: &Arc<StreamStats>,
) -> (Renderer<Aggregate<C>>, Writer, Arc<LinkStats>) {
    let channels = format.input_channels;
    let spec = Spec { channels, written: input_rate, read: format.sample_rate, kind: DeviceKind::Input };
    let (writer, reader, link) = bridge(spec, stats.clone());
    let parts = Parts {
        clock,
        stats: stats.clone(),
        inputs: vec![Input { reader: Some(reader), side: Side { offset: 0, channels } }],
        outputs: Vec::new(),
        main_channels: format.output_channels,
        links: vec![link.clone()],
    };
    // the bridge brings the input, not the ring of the renderer
    let format = StreamFormat { input_channels: 0, ..format };
    let renderer = Renderer::new(Aggregate::new(callback, parts), None, format, stats.clone());
    (renderer, writer, link)
}

/// A device beside the main one, opened: its stream, and how it is joined to the main one.
struct Opened<E> {
    stream: cpal::Stream,
    channels: usize,
    end: E,
    link: Arc<LinkStats>,
}

impl World {
    /// The main device: its clock calls the callback, at its rate.
    fn main(&self) -> &Resolved {
        &self.outputs[0]
    }

    /// Opens everything, the main output with `main` (a configuration at its rate), and starts it.
    fn run<C: AudioCallback>(
        &self,
        main: cpal::SupportedStreamConfig,
        make_callback: &mut impl FnMut(&MultiFormat) -> C,
    ) -> Result<RunningMulti, AudioError> {
        let stats = Arc::new(StreamStats::default());
        let clock = Clock::start();
        let mut streams = Vec::new();
        let (mut heard, mut input_links, mut native) = (Vec::new(), Vec::new(), None);
        for (n, input) in self.inputs.iter().enumerate() {
            if self.native == Some(n) {
                let opened = self.open_native(input, &stats).inspect_err(|e| refused(input, e))?;
                heard.push((None, opened.channels));
                native = Some((opened.ring, opened.channels));
                streams.push(opened.stream);
            } else {
                let opened = self.open_input(input, clock, &stats).inspect_err(|e| refused(input, e))?;
                heard.push((Some(opened.end), opened.channels));
                input_links.push(Link {
                    device: input.reference.clone(),
                    kind: DeviceKind::Input,
                    sample_rate: input.rate,
                    stats: opened.link,
                });
                streams.push(opened.stream);
            }
        }
        let mut sent = Vec::new();
        let mut output_links = Vec::new();
        for other in &self.outputs[1..] {
            let opened = self.open_output(other, clock, &stats).inspect_err(|e| refused(other, e))?;
            sent.push((opened.end, opened.channels));
            output_links.push(Link {
                device: other.reference.clone(),
                kind: DeviceKind::Output,
                sample_rate: other.rate,
                stats: opened.link,
            });
            streams.push(opened.stream);
        }

        let main_channels = usize::from(main.channels());
        let output_channels: Vec<usize> =
            [main_channels].into_iter().chain(sent.iter().map(|(_, c)| *c)).collect();
        let input_channels: Vec<usize> = heard.iter().map(|(_, channels)| *channels).collect();
        let format = MultiFormat {
            sample_rate: self.main().rate,
            outputs: plan::sides(&output_channels),
            inputs: plan::sides(&input_channels),
        };
        let links: Vec<Link> = output_links.into_iter().chain(input_links).collect();
        let aggregate = Aggregate::new(
            make_callback(&format),
            Parts {
                clock,
                stats: stats.clone(),
                inputs: heard
                    .into_iter()
                    .zip(&format.inputs)
                    .map(|((reader, _), &side)| Input { reader, side })
                    .collect(),
                outputs: sent
                    .into_iter()
                    .zip(&format.outputs[1..])
                    .map(|((writer, _), &side)| Output { writer, side })
                    .collect(),
                main_channels,
                links: links.iter().map(|link| link.stats.clone()).collect(),
            },
        );

        let (config, buffer_frames) = stream_config(&main, self.main().buffer_frames);
        let (ring, native_channels) = native.map_or((None, 0), |(ring, channels)| (Some(ring), channels));
        let stream_format = StreamFormat {
            sample_rate: format.sample_rate,
            input_channels: native_channels,
            output_channels: main_channels,
            buffer_frames,
        };
        let mut renderer = Renderer::new(aggregate, ring, stream_format, stats.clone());
        let output = output_stream(
            &self.main().device,
            config,
            main.sample_format(),
            move |data| renderer.render(data),
            error_handler(stats.clone()),
        )
        .inspect_err(|e| refused(self.main(), e))?;

        for stream in &streams {
            stream.play()?;
        }
        output.play()?;
        // the main output stops first, then the others
        let mut all = vec![output];
        all.extend(streams);
        Ok(RunningMulti {
            running: Some(Running::Several(all)),
            format,
            stats,
            outputs: self.outputs.iter().map(|r| r.reference.clone()).collect(),
            inputs: self.inputs.iter().map(|r| r.reference.clone()).collect(),
            links,
        })
    }

    /// An input that is a side of the main device's driver: its frames come into a ring, as they do
    /// where one device is opened.
    fn open_native(
        &self,
        input: &Resolved,
        stats: &Arc<StreamStats>,
    ) -> Result<crate::stream::Input, AudioError> {
        let mut tried = input.offer.at(input.rate).into_iter().peekable();
        loop {
            let config =
                tried.next().ok_or_else(|| AudioError::DeviceNotFound(input.reference.name.clone()))?;
            match open_input_with(&input.device, config, input.rate, stats) {
                Err(e) if tried.peek().is_some() => {
                    warn!("input refused with all its channels ({e}): trying fewer")
                }
                opened => return opened,
            }
        }
    }

    /// An input beside the main device: its frames go into a bridge, read by the main device's
    /// callback.
    fn open_input(
        &self,
        input: &Resolved,
        clock: Clock,
        stats: &Arc<StreamStats>,
    ) -> Result<Opened<Reader>, AudioError> {
        let mut tried = input.offer.at(input.rate).into_iter().peekable();
        loop {
            let config =
                tried.next().ok_or_else(|| AudioError::DeviceNotFound(input.reference.name.clone()))?;
            let channels = usize::from(config.channels());
            let spec =
                Spec { channels, written: input.rate, read: self.main().rate, kind: DeviceKind::Input };
            let (mut writer, reader, link) = bridge(spec, stats.clone());
            let (stream_config, _) = stream_config(&config, input.buffer_frames);
            let opened = input_stream(
                &input.device,
                stream_config,
                config.sample_format(),
                move |frames| writer.write(frames, clock.now()),
                error_handler(stats.clone()),
            );
            match opened {
                Ok(stream) => return Ok(Opened { stream, channels, end: reader, link }),
                Err(e) if tried.peek().is_some() => {
                    warn!("input refused with all its channels ({e}): trying fewer")
                }
                Err(e) => return Err(e),
            }
        }
    }

    /// An output beside the main device: it plays what the main device's callback gives it through
    /// a bridge.
    fn open_output(
        &self,
        output: &Resolved,
        clock: Clock,
        stats: &Arc<StreamStats>,
    ) -> Result<Opened<Writer>, AudioError> {
        let mut tried = output.offer.at(output.rate).into_iter().peekable();
        loop {
            let config =
                tried.next().ok_or_else(|| AudioError::DeviceNotFound(output.reference.name.clone()))?;
            let channels = usize::from(config.channels());
            let spec =
                Spec { channels, written: self.main().rate, read: output.rate, kind: DeviceKind::Output };
            let (writer, mut reader, link) = bridge(spec, stats.clone());
            let (stream_config, _) = stream_config(&config, output.buffer_frames);
            let opened = output_stream(
                &output.device,
                stream_config,
                config.sample_format(),
                move |data| reader.read(data, clock.now()),
                error_handler(stats.clone()),
            );
            match opened {
                Ok(stream) => return Ok(Opened { stream, channels, end: writer, link }),
                Err(e) if tried.peek().is_some() => {
                    warn!("output refused with all its channels ({e}): trying fewer")
                }
                Err(e) => return Err(e),
            }
        }
    }
}

/// Says which device an error that stops everything came from.
fn refused(device: &Resolved, error: &AudioError) {
    warn!("{} could not be opened: {error}", device.reference.name);
}

/// The stream configuration for `config`, with the period asked for brought into the range the
/// driver accepts: and that period.
fn stream_config(
    config: &cpal::SupportedStreamConfig,
    requested: Option<u32>,
) -> (cpal::StreamConfig, Option<u32>) {
    let mut stream = config.config();
    let frames = requested.map(|frames| supported_buffer(frames, config.buffer_size()));
    if let Some(frames) = frames {
        stream.buffer_size = cpal::BufferSize::Fixed(frames);
    }
    (stream, frames)
}

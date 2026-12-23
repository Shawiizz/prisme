//! Opening the devices of several: each beside the main one on a stream of its own, joined to
//! the main one's callback by a bridge.

use super::aggregate::{Aggregate, Input, Output, Parts};
use super::plan::{self, Found, Offer};
use super::{Endpoint, Link, MultiFormat, MultiSettings, Running, RunningMulti};
use crate::bridge::{bridge, Clock, LinkStats, Reader, Spec, Writer};
use crate::devices::{configs, device_ref, drivers, find, same_card, Backend, DeviceKind, DeviceRef};
use crate::formats::{input_stream, output_stream};
use crate::stream::{
    error_handler, open_input_with, same_driver, supported_buffer, Renderer, StreamFormat, StreamStats,
};
use crate::{AudioCallback, AudioError};
use cpal::traits::{DeviceTrait, StreamTrait};
use std::sync::Arc;
use tracing::{info, warn};

/// An endpoint found, and what it offers.
struct Resolved {
    backend: Backend,
    device: cpal::Device,
    reference: DeviceRef,
    offer: Offer,
    buffer_frames: Option<u32>,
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
    let ranges = match kind {
        DeviceKind::Output => device.supported_output_configs().map(Iterator::collect),
        DeviceKind::Input => device.supported_input_configs().map(Iterator::collect),
    };
    let offer = Offer { configs: configs(&device, kind)?, ranges: ranges.unwrap_or_default() };
    Ok(Resolved {
        backend: endpoint.backend,
        device,
        reference,
        offer,
        buffer_frames: endpoint.buffer_frames,
    })
}

/// The devices found, to open at `rate`.
struct World {
    outputs: Vec<Resolved>,
    inputs: Vec<Resolved>,
    rate: u32,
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
    let inputs = settings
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
    let offers: Vec<Offer> = all().map(|(_, r)| r.offer.clone()).collect();
    let rate = plan::common_rate(&offers).ok_or_else(|| {
        let kinds: Vec<DeviceKind> = found.iter().map(|f| f.kind).collect();
        let names: Vec<String> = found.iter().map(|f| f.name.clone()).collect();
        plan::mismatch(&offers, &kinds, &names)
    })?;

    info!(
        "{} outputs and {} inputs at {rate} Hz, led by {}",
        outputs.len(),
        inputs.len(),
        outputs[0].reference.name
    );
    let devices: Vec<(Backend, &DeviceRef)> = inputs.iter().map(|r| (r.backend, &r.reference)).collect();
    let native = plan::native_input((outputs[0].backend, &outputs[0].reference), &devices, same_card);
    let world = World { outputs, inputs, rate, native };
    let mut tried = world.outputs[0].offer.at(rate).into_iter().peekable();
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

/// A device beside the main one, opened: its stream, and how it is joined to the main one.
struct Opened<E> {
    stream: cpal::Stream,
    channels: usize,
    end: E,
    link: Arc<LinkStats>,
}

impl World {
    /// Opens everything, the main output with `main` (a configuration at the rate), and starts it.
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
                stats: opened.link,
            });
            streams.push(opened.stream);
        }

        let main_channels = usize::from(main.channels());
        let output_channels: Vec<usize> =
            [main_channels].into_iter().chain(sent.iter().map(|(_, c)| *c)).collect();
        let input_channels: Vec<usize> = heard.iter().map(|(_, channels)| *channels).collect();
        let format = MultiFormat {
            sample_rate: self.rate,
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

        let (config, buffer_frames) = stream_config(&main, self.outputs[0].buffer_frames);
        let (ring, native_channels) = native.map_or((None, 0), |(ring, channels)| (Some(ring), channels));
        let stream_format = StreamFormat {
            sample_rate: self.rate,
            input_channels: native_channels,
            output_channels: main_channels,
            buffer_frames,
        };
        let mut renderer = Renderer::new(aggregate, ring, stream_format, stats.clone());
        let output = output_stream(
            &self.outputs[0].device,
            config,
            main.sample_format(),
            move |data| renderer.render(data),
            error_handler(stats.clone()),
        )
        .inspect_err(|e| refused(&self.outputs[0], e))?;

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
        let mut tried = input.offer.at(self.rate).into_iter().peekable();
        loop {
            let config =
                tried.next().ok_or_else(|| AudioError::DeviceNotFound(input.reference.name.clone()))?;
            match open_input_with(&input.device, config, self.rate, stats) {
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
        let mut tried = input.offer.at(self.rate).into_iter().peekable();
        loop {
            let config =
                tried.next().ok_or_else(|| AudioError::DeviceNotFound(input.reference.name.clone()))?;
            let channels = usize::from(config.channels());
            let spec = Spec { channels, sample_rate: self.rate, kind: DeviceKind::Input };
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
        let mut tried = output.offer.at(self.rate).into_iter().peekable();
        loop {
            let config =
                tried.next().ok_or_else(|| AudioError::DeviceNotFound(output.reference.name.clone()))?;
            let channels = usize::from(config.channels());
            let spec = Spec { channels, sample_rate: self.rate, kind: DeviceKind::Output };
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

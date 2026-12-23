//! Several devices as the engine sees them: one input and one output, the channels of the
//! devices one after the other, called with each period of the main device. The devices beside it
//! are joined to it by bridges: their inputs are read from them, their outputs written to them.

use super::Side;
use crate::bridge::{Clock, LinkStats, Reader, Writer};
use crate::formats::MAX_PERIOD;
use crate::stream::StreamStats;
use crate::AudioCallback;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::Arc;

/// An input of the aggregate.
pub(super) struct Input {
    /// The bridge from the device it is read from; `None` for the main device's own, which the
    /// stream's ring brings in.
    pub reader: Option<Reader>,
    pub side: Side,
}

/// An output of the aggregate beside the main device's, which goes into a bridge.
pub(super) struct Output {
    pub writer: Writer,
    pub side: Side,
}

pub(super) struct Parts {
    pub clock: Clock,
    pub stats: Arc<StreamStats>,
    pub inputs: Vec<Input>,
    pub outputs: Vec<Output>,
    /// The channels of the main device's output: the first of the aggregate's.
    pub main_channels: usize,
    pub links: Vec<Arc<LinkStats>>,
}

/// What the engine's callback is called through.
pub(super) struct Aggregate<C> {
    callback: C,
    clock: Clock,
    stats: Arc<StreamStats>,
    inputs: Vec<Input>,
    outputs: Vec<Output>,
    input_channels: usize,
    output_channels: usize,
    links: Vec<Arc<LinkStats>>,
    heard: Vec<f32>,
    played: Vec<f32>,
    lane: Vec<f32>,
}

impl<C: AudioCallback> Aggregate<C> {
    pub(super) fn new(callback: C, parts: Parts) -> Self {
        let input_channels = parts.inputs.iter().map(|i| i.side.channels).sum();
        let output_channels =
            parts.main_channels + parts.outputs.iter().map(|o| o.side.channels).sum::<usize>();
        let widest = parts
            .inputs
            .iter()
            .map(|i| i.side.channels)
            .chain(parts.outputs.iter().map(|o| o.side.channels))
            .max();
        Self {
            callback,
            clock: parts.clock,
            stats: parts.stats,
            inputs: parts.inputs,
            outputs: parts.outputs,
            input_channels,
            output_channels,
            links: parts.links,
            heard: vec![0.0; MAX_PERIOD * input_channels],
            played: vec![0.0; MAX_PERIOD * output_channels],
            lane: vec![0.0; MAX_PERIOD * widest.unwrap_or(0)],
        }
    }

    /// The largest drift of the links, as the statistics tell it.
    fn report_drift(&self) {
        let drift = self.links.iter().map(|link| link.drift_ppm.load(Relaxed)).max_by_key(|ppm| ppm.abs());
        self.stats.drift_ppm.store(drift.unwrap_or(0), Relaxed);
    }
}

impl<C: AudioCallback> AudioCallback for Aggregate<C> {
    fn process(&mut self, native: &[f32], native_channels: usize, output: &mut [f32], main_channels: usize) {
        let frames = (output.len() / main_channels.max(1)).min(MAX_PERIOD);
        output[frames * main_channels..].fill(0.0);
        if frames == 0 {
            return;
        }
        let now = self.clock.now();
        let heard = &mut self.heard[..frames * self.input_channels];
        for input in &mut self.inputs {
            let lane = &mut self.lane[..frames * input.side.channels];
            match &mut input.reader {
                None => {
                    lane.fill(0.0);
                    gather(native, native_channels, Side { offset: 0, channels: input.side.channels }, lane);
                }
                Some(reader) => reader.read(lane, now),
            }
            scatter(lane, heard, self.input_channels, input.side);
        }
        let heard: &[f32] = heard;
        let played = &mut self.played[..frames * self.output_channels];
        played.fill(0.0);
        self.callback.process(heard, self.input_channels, played, self.output_channels);

        let main = Side { offset: 0, channels: main_channels };
        gather(played, self.output_channels, main, &mut output[..frames * main_channels]);
        // what the callback took is not the time the frames wait: they come when it is done
        let done = self.clock.now();
        for other in &mut self.outputs {
            let lane = &mut self.lane[..frames * other.side.channels];
            gather(played, self.output_channels, other.side, lane);
            other.writer.write(lane, done);
        }
        self.report_drift();
    }
}

/// The columns of `side` of `from` (`stride` channels to a frame), into `lane`, frame by frame.
pub(super) fn gather(from: &[f32], stride: usize, side: Side, lane: &mut [f32]) {
    if stride == 0 || side.channels == 0 || side.offset + side.channels > stride {
        return;
    }
    for (source, target) in from.chunks_exact(stride).zip(lane.chunks_exact_mut(side.channels)) {
        target.copy_from_slice(&source[side.offset..side.offset + side.channels]);
    }
}

/// `lane` (the channels of `side` to a frame) into the columns of `side` of `to`, which has
/// `stride` channels to a frame.
pub(super) fn scatter(lane: &[f32], to: &mut [f32], stride: usize, side: Side) {
    if stride == 0 || side.channels == 0 || side.offset + side.channels > stride {
        return;
    }
    for (source, target) in lane.chunks_exact(side.channels).zip(to.chunks_exact_mut(stride)) {
        target[side.offset..side.offset + side.channels].copy_from_slice(source);
    }
}

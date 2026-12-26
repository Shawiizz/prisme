//! Recording: the engine copies what it records into a lock-free queue that a writer on
//! the control side empties to a file. If the writer falls behind, the samples that do
//! not fit are counted, never waited for.

use crate::command::RecordSource;

pub(crate) struct Recording {
    pub(crate) source: RecordSource,
    pub(crate) sink: rtrb::Producer<f32>,
    pub(crate) frames: u64,
    pub(crate) dropped: u64,
}

impl Recording {
    /// Queues interleaved stereo.
    pub(crate) fn push(&mut self, stereo: &[f32]) {
        let frames = stereo.len() / 2;
        let fits = (self.sink.slots() / 2).min(frames);
        if let Ok(chunk) = self.sink.write_chunk_uninit(fits * 2) {
            chunk.fill_from_iter(stereo.iter().copied());
        }
        self.frames += frames as u64;
        self.dropped += (frames - fits) as u64;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_does_not_fit_is_counted_not_waited_for() {
        let (sink, mut written) = rtrb::RingBuffer::new(6);
        let mut r = Recording { source: RecordSource::Master, sink, frames: 0, dropped: 0 };
        r.push(&[0.1, 0.2, 0.3, 0.4]);
        r.push(&[0.5, 0.6, 0.7, 0.8]);
        assert_eq!((r.frames, r.dropped), (4, 1));
        let got: Vec<f32> = std::iter::from_fn(|| written.pop().ok()).collect();
        assert_eq!(got, [0.1, 0.2, 0.3, 0.4, 0.5, 0.6]);
    }
}

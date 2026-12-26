//! Channels of the sound cards, as the engine is given them: what comes in by several, or plays on
//! several, adds up.

/// How many places a signal comes in by, or plays on, at once.
pub const FANOUT: usize = 8;
/// How many inputs are sent straight to an output at once.
const THROUGHS: usize = 16;

/// A stereo pair of channels, or one on its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Channels {
    /// The first (0-based).
    pub first: u16,
    pub stereo: bool,
}

impl Channels {
    /// None out of any device's reach.
    pub fn new(first: usize, stereo: bool) -> Option<Self> {
        u16::try_from(first).ok().filter(|&first| first < Packed::ALONE).map(|first| Self { first, stereo })
    }

    /// The left and the right of `frame`, one channel on both; silence where it has not them all.
    fn read(self, frame: &[f32]) -> [f32; 2] {
        let left = usize::from(self.first);
        match (frame.get(left), frame.get(left + usize::from(self.stereo))) {
            (Some(&l), Some(&r)) => [l, r],
            _ => [0.0; 2],
        }
    }

    /// Adds `l` and `r` to `frame`, together on one channel, or on the first of a pair it has half of.
    fn add(self, frame: &mut [f32], [l, r]: [f32; 2]) {
        let left = usize::from(self.first);
        if self.stereo && left + 1 < frame.len() {
            frame[left] += l;
            frame[left + 1] += r;
        } else if let Some(out) = frame.get_mut(left) {
            *out += (l + r) * 0.5;
        }
    }
}

/// [`Channels`], or none, in two bytes: the engine is told them in commands, which stay small.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Packed(u16);

impl Packed {
    const NONE: Self = Self(u16::MAX);
    /// Set on a channel on its own.
    const ALONE: u16 = 1 << 15;

    fn of(channels: Channels) -> Self {
        Self(channels.first | if channels.stereo { 0 } else { Self::ALONE })
    }

    fn channels(self) -> Option<Channels> {
        let channels = Channels { first: self.0 & !Self::ALONE, stereo: self.0 & Self::ALONE == 0 };
        (self != Self::NONE).then_some(channels)
    }
}

/// Where a signal comes in by, or plays: at most [`FANOUT`] places, each once.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChannelSet([Packed; FANOUT]);

impl ChannelSet {
    /// Nowhere.
    pub const NONE: Self = Self([Packed::NONE; FANOUT]);

    /// The pair that starts at `first`.
    pub fn pair(first: usize) -> Self {
        Self::pairs([first])
    }

    /// The pairs that start at `firsts`.
    pub fn pairs(firsts: impl IntoIterator<Item = usize>) -> Self {
        Self::of(firsts.into_iter().filter_map(|first| Channels::new(first, true)))
    }

    pub fn of(channels: impl IntoIterator<Item = Channels>) -> Self {
        let mut set = Self::NONE;
        let mut taken = 0;
        for each in channels.into_iter().map(Packed::of) {
            if taken < FANOUT && !set.0.contains(&each) {
                set.0[taken] = each;
                taken += 1;
            }
        }
        set
    }

    pub fn iter(self) -> impl Iterator<Item = Channels> {
        self.0.into_iter().filter_map(Packed::channels)
    }

    pub fn is_empty(self) -> bool {
        self.0[0] == Packed::NONE
    }

    /// Fills `stereo` with what comes in by them in `input`, of `in_ch` channels a frame, from its
    /// frame `offset`: each as `heard` has it.
    pub(crate) fn read(
        self,
        input: &[f32],
        in_ch: usize,
        offset: usize,
        stereo: &mut [f32],
        heard: impl Fn(Channels, [f32; 2]) -> [f32; 2],
    ) {
        stereo.fill(0.0);
        let frames = input.chunks_exact(in_ch.max(1)).skip(offset);
        for (out, frame) in stereo.chunks_exact_mut(2).zip(frames) {
            for channels in self.iter() {
                let [l, r] = heard(channels, channels.read(frame));
                out[0] += l;
                out[1] += r;
            }
        }
    }

    /// Adds `stereo` to `out`, of `out_ch` channels a frame, on each of them, each frame at the
    /// gains `gains` gives its left and its right.
    pub(crate) fn play(
        self,
        stereo: &[f32],
        out: &mut [f32],
        out_ch: usize,
        mut gains: impl FnMut(usize) -> [f32; 2],
    ) {
        if self.is_empty() {
            return;
        }
        for (i, (frame, src)) in out.chunks_exact_mut(out_ch).zip(stereo.chunks_exact(2)).enumerate() {
            let [l, r] = gains(i);
            for channels in self.iter() {
                channels.add(frame, [src[0] * l, src[1] * r]);
            }
        }
    }
}

impl Default for ChannelSet {
    fn default() -> Self {
        Self::NONE
    }
}

/// An input sent straight to an output, past the decks and the mixer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Through {
    pub from: Channels,
    pub to: Channels,
}

/// The inputs sent straight to an output, the first [`THROUGHS`] of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Throughs([[Packed; 2]; THROUGHS]);

impl Throughs {
    pub const NONE: Self = Self([[Packed::NONE; 2]; THROUGHS]);

    pub fn of(throughs: impl IntoIterator<Item = Through>) -> Self {
        let mut set = Self::NONE;
        for (place, through) in set.0.iter_mut().zip(throughs) {
            *place = [through.from, through.to].map(Packed::of);
        }
        set
    }

    pub fn iter(self) -> impl Iterator<Item = Through> {
        let through = |[from, to]: [Packed; 2]| Some(Through { from: from.channels()?, to: to.channels()? });
        self.0.into_iter().filter_map(through)
    }

    /// Adds to `out` what comes in by each in `input`, from its frame `offset`.
    pub(crate) fn play(self, input: &[f32], in_ch: usize, offset: usize, out: &mut [f32], out_ch: usize) {
        for Through { from, to } in self.iter() {
            let frames = input.chunks_exact(in_ch.max(1)).skip(offset);
            for (played, came) in out.chunks_exact_mut(out_ch).zip(frames) {
                to.add(played, from.read(came));
            }
        }
    }
}

impl Default for Throughs {
    fn default() -> Self {
        Self::NONE
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const INPUT: [f32; 8] = [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0];

    fn one(first: u16) -> Channels {
        Channels { first, stereo: false }
    }

    fn read(set: ChannelSet, offset: usize) -> [f32; 4] {
        let mut out = [9.0; 4];
        set.read(&INPUT, 4, offset, &mut out, |_, heard| heard);
        out
    }

    #[test]
    fn what_comes_in_by_several_adds_up() {
        assert_eq!(read(ChannelSet::pair(2), 0), [3.0, 4.0, 7.0, 8.0]);
        assert_eq!(read(ChannelSet::pairs([0, 2]), 0), [4.0, 6.0, 12.0, 14.0]);
        assert_eq!(read(ChannelSet::of([one(1)]), 0), [2.0, 2.0, 6.0, 6.0], "one is heard on both sides");
        assert_eq!(read(ChannelSet::pair(2), 1), [7.0, 8.0, 0.0, 0.0], "silence once the input ends");
    }

    #[test]
    fn channels_the_input_has_not_are_silence() {
        assert_eq!(read(ChannelSet::pair(3), 0), [0.0; 4], "a pair cut by the channel count");
        assert_eq!(read(ChannelSet::NONE, 0), [0.0; 4]);
        let mut out = [9.0; 4];
        ChannelSet::pair(0).read(&[], 0, 0, &mut out, |_, heard| heard);
        assert_eq!(out, [0.0; 4], "no input at all");
    }

    #[test]
    fn it_plays_on_each_and_on_one_channel_both_sides_together() {
        let mut out = [0.0; 4];
        let set = ChannelSet::of([Channels { first: 0, stereo: true }, one(2)]);
        set.play(&[0.2, 0.4], &mut out, 4, |_| [1.0; 2]);
        for (played, wanted) in out.iter().zip([0.2, 0.4, 0.3, 0.0]) {
            assert!((played - wanted).abs() < 1e-6, "{out:?}");
        }
    }

    #[test]
    fn a_pair_beyond_the_channels_of_the_output_is_summed_or_skipped() {
        let mut out = [0.0f32; 3];
        ChannelSet::pair(2).play(&[0.2, 0.4], &mut out, 3, |_| [1.0; 2]);
        assert!((out[2] - 0.3).abs() < 1e-6);
        let mut out = [0.0f32; 2];
        ChannelSet::pair(2).play(&[0.2, 0.4], &mut out, 2, |_| [1.0; 2]);
        assert_eq!(out, [0.0, 0.0]);
    }

    #[test]
    fn a_set_keeps_each_place_once_and_the_first_few() {
        let firsts = |set: ChannelSet| set.iter().map(|c| c.first).collect::<Vec<_>>();
        assert_eq!(firsts(ChannelSet::pairs([2, 2, 4])), [2, 4]);
        assert_eq!(ChannelSet::pairs((0..=FANOUT).map(|n| 2 * n)).iter().count(), FANOUT);
        assert!(ChannelSet::NONE.is_empty() && ChannelSet::pairs([]).is_empty());
        assert!(ChannelSet::pairs([40_000, 70_000]).is_empty(), "channels out of any device's reach");
        assert_eq!(ChannelSet::of([one(3)]).iter().collect::<Vec<_>>(), [one(3)]);
    }

    #[test]
    fn an_input_goes_straight_to_an_output() {
        let through = |from, to| Through { from, to };
        let pair = |first| Channels { first, stereo: true };
        let mut out = [0.0; 4];
        let both = Throughs::of([through(pair(0), pair(0)), through(one(3), pair(0))]);
        both.play(&INPUT, 4, 0, &mut out, 2);
        assert_eq!(out, [5.0, 6.0, 13.0, 14.0]);
    }
}

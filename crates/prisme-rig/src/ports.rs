//! The ends of a cable: what plays (the sources), what takes it (the sinks), and which of them
//! can be joined.

use crate::device::DeviceKey;
use serde::{Deserialize, Serialize};

/// Channels of a device: a stereo pair, or one channel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(rename = "ChannelSpan"))]
pub struct Span {
    /// The first channel (0-based).
    pub first: u16,
    pub stereo: bool,
}

impl Span {
    /// The pair `n` (0 is channels 1-2).
    pub fn pair(n: u16) -> Self {
        Self { first: 2 * n, stereo: true }
    }

    pub fn mono(channel: u16) -> Self {
        Self { first: channel, stereo: false }
    }

    /// One past its last channel.
    pub fn end(self) -> usize {
        usize::from(self.first) + if self.stereo { 2 } else { 1 }
    }

    pub fn overlaps(self, other: Self) -> bool {
        usize::from(self.first) < other.end() && usize::from(other.first) < self.end()
    }
}

/// What plays into a cable.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(rename = "CableSource"))]
pub enum Source {
    /// A deck, after its own effects, before the software mixer.
    Deck { deck: u8 },
    /// The software mixer's master.
    Master,
    /// The cued decks, and the preview of the library.
    Headphones,
    /// The master again, at a level of its own, for the booth's monitors.
    Booth,
    /// Inputs of a sound card.
    Input { device: DeviceKey, span: Span },
    /// A record played by Prisme itself, to try the vinyl control without a turntable.
    Simulated,
}

/// What a cable plays into.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(rename = "CableSink"))]
pub enum Sink {
    /// Outputs of a sound card: what several cables play into adds up.
    Output {
        device: DeviceKey,
        span: Span,
    },
    /// A channel of the software mixer.
    Mixer {
        deck: u8,
    },
    /// A deck, for what comes into it: the timecode of a record, or a sound it plays through.
    Deck {
        deck: u8,
    },
    Mic,
    Aux,
    /// The recording, in place of Prisme's own master: what a mixer of the DJ's sends back.
    Record,
}

impl Sink {
    /// Whether it takes one cable only: a new one replaces it. Outputs add up.
    pub fn takes_one(&self) -> bool {
        !matches!(self, Sink::Output { .. })
    }
}

/// One cable, from what plays to what takes it.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(rename = "RigCable"))]
pub struct Cable {
    pub from: Source,
    pub to: Sink,
}

/// Why two ports cannot be joined.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(rename = "CableRefusal"))]
pub enum Refusal {
    /// What plays there is not made for what takes it.
    Incompatible,
    /// There is no such deck.
    NoDeck,
    /// A pair is needed, not a single channel.
    NeedsAPair,
}

impl Cable {
    /// Whether `from` can play into `to`, with `decks` decks.
    pub fn check(&self, decks: usize) -> Result<(), Refusal> {
        let deck_ok = |deck: u8| usize::from(deck) < decks;
        match (&self.from, &self.to) {
            (Source::Deck { deck }, Sink::Mixer { deck: channel }) if deck == channel => {
                deck_ok(*deck).then_some(()).ok_or(Refusal::NoDeck)
            }
            (Source::Deck { deck }, Sink::Output { span, .. }) => {
                if !deck_ok(*deck) {
                    return Err(Refusal::NoDeck);
                }
                span.stereo.then_some(()).ok_or(Refusal::NeedsAPair)
            }
            (Source::Master | Source::Headphones | Source::Booth, Sink::Output { span, .. }) => {
                span.stereo.then_some(()).ok_or(Refusal::NeedsAPair)
            }
            (Source::Input { span, .. }, Sink::Deck { deck }) => {
                if !deck_ok(*deck) {
                    return Err(Refusal::NoDeck);
                }
                span.stereo.then_some(()).ok_or(Refusal::NeedsAPair)
            }
            (Source::Input { .. }, Sink::Mic | Sink::Aux) => Ok(()),
            (Source::Input { span, .. }, Sink::Record) => {
                span.stereo.then_some(()).ok_or(Refusal::NeedsAPair)
            }
            (Source::Simulated, Sink::Deck { deck: 0 }) => Ok(()),
            _ => Err(Refusal::Incompatible),
        }
    }

    pub fn is_valid(&self, decks: usize) -> bool {
        self.check(decks).is_ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(name: &str) -> DeviceKey {
        DeviceKey::new(name)
    }

    fn cable(from: Source, to: Sink) -> Cable {
        Cable { from, to }
    }

    #[test]
    fn what_plays_goes_to_what_takes_it() {
        let out = |span| Sink::Output { device: key("card"), span };
        let input = |span| Source::Input { device: key("card"), span };
        let ok = |from, to| cable(from, to).check(4);
        assert_eq!(ok(Source::Master, out(Span::pair(0))), Ok(()));
        assert_eq!(ok(Source::Headphones, out(Span::pair(1))), Ok(()));
        assert_eq!(ok(Source::Booth, out(Span::pair(2))), Ok(()));
        assert_eq!(ok(Source::Deck { deck: 1 }, out(Span::pair(1))), Ok(()));
        assert_eq!(ok(Source::Deck { deck: 1 }, Sink::Mixer { deck: 1 }), Ok(()));
        assert_eq!(ok(input(Span::pair(0)), Sink::Deck { deck: 0 }), Ok(()));
        assert_eq!(ok(input(Span::mono(2)), Sink::Mic), Ok(()));
        assert_eq!(ok(input(Span::pair(2)), Sink::Aux), Ok(()));
        assert_eq!(ok(input(Span::pair(2)), Sink::Record), Ok(()));
        assert_eq!(ok(Source::Simulated, Sink::Deck { deck: 0 }), Ok(()));
    }

    #[test]
    fn the_rest_is_refused_and_says_why() {
        let out = Sink::Output { device: key("card"), span: Span::pair(0) };
        let input = Source::Input { device: key("card"), span: Span::pair(0) };
        let refused = |from, to| cable(from, to).check(2);
        assert_eq!(refused(Source::Master, Sink::Mic), Err(Refusal::Incompatible));
        assert_eq!(refused(Source::Master, Sink::Record), Err(Refusal::Incompatible), "by itself");
        assert_eq!(
            refused(input.clone(), out.clone()),
            Err(Refusal::Incompatible),
            "no loop through the card"
        );
        assert_eq!(refused(Source::Deck { deck: 0 }, Sink::Mixer { deck: 1 }), Err(Refusal::Incompatible));
        assert_eq!(refused(Source::Deck { deck: 3 }, out.clone()), Err(Refusal::NoDeck));
        assert_eq!(refused(input, Sink::Deck { deck: 2 }), Err(Refusal::NoDeck));
        assert_eq!(refused(Source::Simulated, Sink::Deck { deck: 1 }), Err(Refusal::Incompatible));
        let mono_out = Sink::Output { device: key("card"), span: Span::mono(0) };
        assert_eq!(refused(Source::Master, mono_out), Err(Refusal::NeedsAPair));
        let mono_in = Source::Input { device: key("card"), span: Span::mono(0) };
        assert_eq!(refused(mono_in, Sink::Deck { deck: 0 }), Err(Refusal::NeedsAPair));
    }

    #[test]
    fn spans_know_where_they_meet() {
        assert!(Span::pair(0).overlaps(Span::mono(1)));
        assert!(!Span::pair(0).overlaps(Span::pair(1)));
        assert!(Span::mono(3).overlaps(Span::pair(1)));
        assert_eq!(Span::pair(2).end(), 6);
        assert_eq!(Span::mono(5).end(), 6);
    }

    #[test]
    fn only_the_outputs_add_up() {
        assert!(!Sink::Output { device: key("card"), span: Span::pair(0) }.takes_one());
        assert!([Sink::Mixer { deck: 0 }, Sink::Deck { deck: 0 }, Sink::Mic, Sink::Aux, Sink::Record]
            .iter()
            .all(Sink::takes_one));
    }
}

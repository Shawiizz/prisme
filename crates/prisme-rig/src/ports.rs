//! The ends of a cable: what plays or drives (the sources), what takes it (the sinks), and which
//! of them can be joined.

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

    pub fn contains(self, other: Self) -> bool {
        self.first <= other.first && other.end() <= self.end()
    }
}

/// A part of a controller.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(rename = "ControlPart"))]
pub enum ControlPart {
    /// What it has for one of its decks, as it numbers them (0 for its first).
    Deck { deck: u8 },
    /// What it has for no deck: its crossfader, its browser.
    Mixer,
}

/// What plays or drives, into a cable.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(rename = "CableSource"))]
pub enum Source {
    /// A deck alone, before Prisme's mixer.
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
    /// The keys and the faders of a part of a controller.
    Control { controller: DeviceKey, part: ControlPart },
}

/// What a cable goes into.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(rename = "CableSink"))]
pub enum Sink {
    /// Outputs of a sound card: what several cables play into adds up.
    Output {
        device: DeviceKey,
        span: Span,
    },
    /// A deck, for what comes into it (the timecode of a record, a sound it plays through) and what
    /// drives it.
    Deck {
        deck: u8,
    },
    /// Prisme's mixer, driven by controllers.
    Mixer,
    Mic,
    Aux,
    /// The recording, in place of Prisme's own master: what a mixer of the DJ's sends back.
    Record,
}

/// One cable.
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
    /// Whether `from` can go into `to`, with `decks` decks.
    pub fn check(&self, decks: usize) -> Result<(), Refusal> {
        let deck = |deck: u8| (usize::from(deck) < decks).then_some(()).ok_or(Refusal::NoDeck);
        let pair = |span: &Span| span.stereo.then_some(()).ok_or(Refusal::NeedsAPair);
        match (&self.from, &self.to) {
            (Source::Deck { deck: from }, Sink::Output { span, .. }) => deck(*from).and(pair(span)),
            (Source::Master | Source::Headphones | Source::Booth, Sink::Output { span, .. }) => pair(span),
            (Source::Input { span, .. }, Sink::Deck { deck: to }) => deck(*to).and(pair(span)),
            (Source::Input { .. }, Sink::Mic | Sink::Aux) => Ok(()),
            (Source::Input { span, .. }, Sink::Record) => pair(span),
            (Source::Simulated, Sink::Deck { deck: 0 }) => Ok(()),
            (Source::Control { part: ControlPart::Deck { .. }, .. }, Sink::Deck { deck: to }) => deck(*to),
            (Source::Control { part: ControlPart::Mixer, .. }, Sink::Mixer) => Ok(()),
            _ => Err(Refusal::Incompatible),
        }
    }

    pub fn is_valid(&self, decks: usize) -> bool {
        self.check(decks).is_ok()
    }

    /// Whether it takes the place of `other`: an input takes one sound at a time, and a deck of a
    /// controller drives one deck.
    pub(crate) fn replaces(&self, other: &Self) -> bool {
        let is_control = |c: &Self| matches!(c.from, Source::Control { .. });
        if is_control(self) {
            return matches!(self.to, Sink::Deck { .. }) && other.from == self.from;
        }
        !matches!(self.to, Sink::Output { .. }) && other.to == self.to && !is_control(other)
    }

    /// The sound device it goes to or comes from, if any.
    pub fn device(&self) -> Option<&DeviceKey> {
        match (&self.from, &self.to) {
            (Source::Input { device, .. }, _) | (_, Sink::Output { device, .. }) => Some(device),
            _ => None,
        }
    }

    /// The controller it comes from, if any.
    pub fn controller(&self) -> Option<&DeviceKey> {
        match &self.from {
            Source::Control { controller, .. } => Some(controller),
            _ => None,
        }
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

    fn control(part: ControlPart) -> Source {
        Source::Control { controller: key("flx4"), part }
    }

    #[test]
    fn what_plays_or_drives_goes_to_what_takes_it() {
        let out = |span| Sink::Output { device: key("card"), span };
        let input = |span| Source::Input { device: key("card"), span };
        let left = control(ControlPart::Deck { deck: 0 });
        for (from, to) in [
            (Source::Master, out(Span::pair(0))),
            (Source::Headphones, out(Span::pair(1))),
            (Source::Booth, out(Span::pair(2))),
            (Source::Deck { deck: 1 }, out(Span::pair(1))),
            (input(Span::pair(0)), Sink::Deck { deck: 0 }),
            (input(Span::mono(2)), Sink::Mic),
            (input(Span::pair(2)), Sink::Aux),
            (input(Span::pair(2)), Sink::Record),
            (Source::Simulated, Sink::Deck { deck: 0 }),
            (left, Sink::Deck { deck: 3 }),
            (control(ControlPart::Mixer), Sink::Mixer),
        ] {
            let cable = cable(from, to);
            assert_eq!(cable.check(4), Ok(()), "{cable:?}");
        }
    }

    #[test]
    fn the_rest_is_refused_and_says_why() {
        let out = Sink::Output { device: key("card"), span: Span::pair(0) };
        let input = Source::Input { device: key("card"), span: Span::pair(0) };
        let left = || control(ControlPart::Deck { deck: 0 });
        let refused = |from, to| cable(from, to).check(2).unwrap_err();
        for (from, to) in [
            (Source::Master, Sink::Mic),
            (Source::Master, Sink::Record),
            (input.clone(), out.clone()),
            (Source::Simulated, Sink::Deck { deck: 1 }),
            (left(), Sink::Mixer),
            (left(), out.clone()),
            (control(ControlPart::Mixer), Sink::Deck { deck: 0 }),
        ] {
            assert_eq!(refused(from, to), Refusal::Incompatible);
        }
        assert_eq!(refused(Source::Deck { deck: 3 }, out), Refusal::NoDeck);
        assert_eq!(refused(input, Sink::Deck { deck: 2 }), Refusal::NoDeck);
        assert_eq!(refused(left(), Sink::Deck { deck: 2 }), Refusal::NoDeck);
        let mono_out = Sink::Output { device: key("card"), span: Span::mono(0) };
        assert_eq!(refused(Source::Master, mono_out), Refusal::NeedsAPair);
        let mono_in = Source::Input { device: key("card"), span: Span::mono(0) };
        assert_eq!(refused(mono_in, Sink::Deck { deck: 0 }), Refusal::NeedsAPair);
    }

    #[test]
    fn a_pair_holds_its_two_channels() {
        assert!(Span::pair(1).contains(Span::mono(3)) && Span::pair(1).contains(Span::pair(1)));
        assert!(!Span::pair(1).contains(Span::mono(4)) && !Span::mono(2).contains(Span::pair(1)));
        assert_eq!((Span::pair(2).end(), Span::mono(5).end()), (6, 6));
    }
}

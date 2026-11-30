//! The drivers of the models whose protocol is messages alone: what each is sent on opening
//! (some a while later), on closing, and again and again while it is open.

use super::{Driver, Hardware, Out, Shown};
use std::time::{Duration, Instant};

/// A message, or the same message on each number of a range (lights swept off).
pub(crate) enum Step {
    Message(&'static [u8]),
    /// `[status, number, value]` for each number from `first` to `last`.
    Sweep {
        status: u8,
        first: u8,
        last: u8,
        value: u8,
    },
}

/// What a model is sent.
pub(crate) struct Messages {
    pub open: &'static [Step],
    /// Messages sent that many milliseconds after opening, once a light show the model plays
    /// by itself is over.
    pub later: &'static [(u32, &'static [u8])],
    pub close: &'static [Step],
    /// A message sent every so many milliseconds while it is open.
    pub keep_alive: Option<(u32, &'static [u8])>,
    /// The values of its lights by colour (`"#rrggbb"`), for the actions that have one.
    pub palette: &'static [(&'static str, u8)],
}

/// What `model` among `models` tells before it opens: its lights' colours, if it has some.
pub(super) fn hardware(models: &'static [(&str, Messages)], model: &str) -> Option<Hardware> {
    let (_, messages) = models.iter().find(|(name, _)| *name == model)?;
    let palette = messages.palette.iter().map(|&(colour, value)| (colour.to_owned(), value)).collect();
    (!messages.palette.is_empty()).then(|| Hardware { palette, ..Hardware::default() })
}

/// The driver of `model` among `models`.
pub(super) fn driver(models: &'static [(&str, Messages)], model: &str) -> Option<Box<dyn Driver>> {
    let (_, messages) = models.iter().find(|(name, _)| *name == model)?;
    Some(sending(messages))
}

/// The driver sending `messages`.
pub(super) fn sending(messages: &'static Messages) -> Box<dyn Driver> {
    Box::new(Sending { messages, opened: Instant::now(), later: 0, kept_alive: Instant::now() })
}

struct Sending {
    messages: &'static Messages,
    opened: Instant,
    /// How many of the later messages went.
    later: usize,
    kept_alive: Instant,
}

fn send(steps: &[Step], out: &mut dyn Out) {
    for step in steps {
        match *step {
            Step::Message(message) => out.send(message),
            Step::Sweep { status, first, last, value } => {
                for number in first..=last {
                    out.send(&[status, number, value]);
                }
            }
        }
    }
}

impl Driver for Sending {
    fn open(&mut self, out: &mut dyn Out) {
        send(self.messages.open, out);
        self.opened = Instant::now();
        self.kept_alive = self.opened;
    }

    fn close(&mut self, out: &mut dyn Out) {
        send(self.messages.close, out);
    }

    fn show(&mut self, _shown: &dyn Shown, out: &mut dyn Out) {
        let since = self.opened.elapsed();
        for &(after_ms, message) in &self.messages.later[self.later..] {
            if since < Duration::from_millis(u64::from(after_ms)) {
                break;
            }
            out.send(message);
            self.later += 1;
        }
        if let Some((every_ms, message)) = self.messages.keep_alive {
            if self.kept_alive.elapsed() >= Duration::from_millis(u64::from(every_ms)) {
                self.kept_alive = Instant::now();
                out.send(message);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::driver::testing::{Sent, Showing};

    static MODELS: &[(&str, Messages)] = &[(
        "Model",
        Messages {
            open: &[
                Step::Message(&[0xf0, 0x7e, 0xf7]),
                Step::Sweep { status: 0x90, first: 1, last: 3, value: 0 },
            ],
            later: &[(0, &[0xb0, 1, 2])],
            close: &[Step::Message(&[0x80, 9, 0])],
            keep_alive: Some((0, &[0xfe])),
            palette: &[],
        },
    )];

    #[test]
    fn a_model_is_sent_its_messages_its_sweeps_one_by_one() {
        let mut model = driver(MODELS, "Model").unwrap();
        let mut sent = Sent::default();
        model.open(&mut sent);
        model.show(&Showing::default(), &mut sent);
        model.close(&mut sent);
        let expected: [&[u8]; 7] = [
            &[0xf0, 0x7e, 0xf7],
            &[0x90, 1, 0],
            &[0x90, 2, 0],
            &[0x90, 3, 0],
            &[0xb0, 1, 2],
            &[0xfe],
            &[0x80, 9, 0],
        ];
        assert_eq!(sent.messages, expected.map(<[u8]>::to_vec));
        assert!(driver(MODELS, "Other").is_none());
    }
}

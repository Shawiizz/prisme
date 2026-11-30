//! What the icon models are sent beyond their lights, and their lights' colours.

use crate::driver::messages::Messages;
use crate::driver::messages::Step::Message;

pub(crate) const MODELS: &[(&str, Messages)] = &[(
    "Icon P1-Nano",
    Messages {
        open: &[],
        close: &[
            Message(&[0xb0, 0x49, 0x20]),
            Message(&[0xb0, 0x48, 0x20]),
            Message(&[0xb0, 0x47, 0x20]),
            Message(&[0xb0, 0x46, 0x20]),
            Message(&[0xb0, 0x45, 0x20]),
            Message(&[0xb0, 0x44, 0x20]),
            Message(&[0xb0, 0x43, 0x20]),
            Message(&[0xb0, 0x42, 0x20]),
            Message(&[0xb0, 0x41, 0x20]),
            Message(&[0xb0, 0x40, 0x20]),
        ],
        palette: &[],
        later: &[],
        keep_alive: None,
    },
)];

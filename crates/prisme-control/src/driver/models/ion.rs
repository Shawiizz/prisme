//! What the ion models are sent beyond their lights, and their lights' colours.

use crate::driver::messages::Messages;
use crate::driver::messages::Step::Sweep;

pub(crate) const MODELS: &[(&str, Messages)] = &[(
    "ION Discover DJ Pro",
    Messages {
        open: &[],
        close: &[Sweep { status: 0x90, first: 48, last: 115, value: 0 }],
        palette: &[],
        later: &[],
        keep_alive: None,
    },
)];

//! What the dj-techtools models are sent beyond their lights, and their lights' colours.

use crate::driver::messages::Messages;
use crate::driver::messages::Step::{Message, Sweep};

pub(crate) const MODELS: &[(&str, Messages)] = &[(
    "DJ TechTools MIDI Fighter Spectra",
    Messages {
        open: &[Message(&[0x93, 0x00, 0x7f])],
        close: &[Sweep { status: 0x93, first: 16, last: 19, value: 18 }],
        palette: &[
            ("#000000", 1),
            ("#c50a08", 19),
            ("#f07800", 31),
            ("#f8d200", 43),
            ("#c4d82e", 55),
            ("#32be44", 67),
            ("#42d4f4", 79),
            ("#0044ff", 91),
            ("#af00cc", 103),
            ("#fca6d7", 115),
            ("#f2f2ff", 122),
            ("#fd4a4a", 19),
            ("#fa8d29", 43),
            ("#ff652e", 31),
        ],
        later: &[],
        keep_alive: None,
    },
)];

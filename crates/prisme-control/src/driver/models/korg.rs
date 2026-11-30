//! What the korg models are sent beyond their lights, and their lights' colours.

use crate::driver::messages::Messages;
use crate::driver::messages::Step::{Message, Sweep};

pub(crate) const MODELS: &[(&str, Messages)] = &[
    (
        "Korg KAOSS DJ",
        Messages {
            open: &[
                Message(&[0xb6, 0x14, 0x7f]),
                Message(&[0xb6, 0x15, 0x7f]),
                Message(&[0xb6, 0x16, 0x7f]),
                Sweep { status: 0xb7, first: 26, last: 29, value: 127 },
                Sweep { status: 0xb8, first: 26, last: 29, value: 127 },
                Message(&[0x97, 0x19, 0x00]),
                Sweep { status: 0x97, first: 15, last: 23, value: 0 },
                Message(&[0x97, 0x1e, 0x00]),
                Message(&[0x97, 0x1d, 0x00]),
                Message(&[0x97, 0x1b, 0x00]),
                Message(&[0x98, 0x19, 0x00]),
                Sweep { status: 0x98, first: 15, last: 23, value: 0 },
                Message(&[0x98, 0x1e, 0x00]),
                Message(&[0x98, 0x1d, 0x00]),
                Message(&[0x98, 0x1b, 0x00]),
                Message(&[0xf0, 0x42, 0x40, 0x00, 0x01, 0x28, 0x00, 0x1f, 0x70, 0x01, 0xf7]),
            ],
            close: &[
                Message(&[0xb6, 0x14, 0x00]),
                Message(&[0xb6, 0x15, 0x00]),
                Message(&[0xb6, 0x16, 0x00]),
                Sweep { status: 0xb7, first: 26, last: 29, value: 0 },
                Sweep { status: 0xb8, first: 26, last: 29, value: 0 },
                Message(&[0x97, 0x19, 0x00]),
                Sweep { status: 0x97, first: 15, last: 23, value: 0 },
                Message(&[0x97, 0x1e, 0x00]),
                Message(&[0x97, 0x1d, 0x00]),
                Message(&[0x97, 0x1b, 0x00]),
                Message(&[0x98, 0x19, 0x00]),
                Sweep { status: 0x98, first: 15, last: 23, value: 0 },
                Message(&[0x98, 0x1e, 0x00]),
                Message(&[0x98, 0x1d, 0x00]),
                Message(&[0x98, 0x1b, 0x00]),
            ],
            palette: &[],
            later: &[],
            keep_alive: None,
        },
    ),
    (
        "Korg nanoKONTROL2",
        Messages {
            open: &[Message(&[0xb0, 0x3c, 0x7f]), Message(&[0xb0, 0x3d, 0x7f]), Message(&[0xb0, 0x3e, 0x7f])],
            close: &[
                Message(&[0xb0, 0x3c, 0x00]),
                Message(&[0xb0, 0x3d, 0x00]),
                Message(&[0xb0, 0x3e, 0x00]),
            ],
            palette: &[],
            later: &[],
            keep_alive: None,
        },
    ),
];

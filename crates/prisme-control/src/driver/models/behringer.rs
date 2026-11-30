//! What the behringer models are sent beyond their lights, and their lights' colours.

use crate::driver::messages::Messages;
use crate::driver::messages::Step::{Message, Sweep};

pub(crate) const MODELS: &[(&str, Messages)] = &[
    (
        "Behringer BCD2000",
        Messages {
            open: &[
                Sweep { status: 0xb0, first: 0, last: 25, value: 0 },
                Message(&[0xb0, 0x64, 0x7f]),
                Message(&[0xb0, 0x63, 0x7f]),
            ],
            close: &[Sweep { status: 0xb0, first: 0, last: 25, value: 0 }],
            palette: &[],
            later: &[],
            keep_alive: None,
        },
    ),
    (
        "Behringer BCD3000",
        Messages {
            open: &[
                Sweep { status: 0xb0, first: 0, last: 25, value: 0 },
                Message(&[0xb0, 0x64, 0x7f]),
                Message(&[0xb0, 0x63, 0x7f]),
            ],
            close: &[Sweep { status: 0xb0, first: 0, last: 25, value: 0 }],
            palette: &[],
            later: &[],
            keep_alive: None,
        },
    ),
    (
        "Behringer B-Control BCR2000",
        Messages { open: &[Message(&[0xc0, 0x00])], close: &[], palette: &[], later: &[], keep_alive: None },
    ),
    (
        "Behringer CMD DV-1 (MIDI channel 1)",
        Messages {
            open: &[
                Sweep { status: 0x90, first: 20, last: 95, value: 0 },
                Sweep { status: 0xb0, first: 20, last: 67, value: 0 },
            ],
            close: &[
                Sweep { status: 0x90, first: 20, last: 95, value: 0 },
                Sweep { status: 0xb0, first: 20, last: 67, value: 0 },
            ],
            palette: &[],
            later: &[],
            keep_alive: None,
        },
    ),
    (
        "Behringer CMD DV-1",
        Messages {
            open: &[
                Sweep { status: 0x96, first: 20, last: 95, value: 0 },
                Sweep { status: 0xb6, first: 20, last: 67, value: 0 },
            ],
            close: &[
                Sweep { status: 0x96, first: 20, last: 95, value: 0 },
                Sweep { status: 0xb6, first: 20, last: 67, value: 0 },
            ],
            palette: &[],
            later: &[],
            keep_alive: None,
        },
    ),
    (
        "Behringer CMD MM-1",
        Messages {
            open: &[],
            close: &[
                Sweep { status: 0x94, first: 0, last: 126, value: 0 },
                Message(&[0xb4, 0x50, 0x30]),
                Message(&[0xb4, 0x51, 0x30]),
            ],
            palette: &[],
            later: &[],
            keep_alive: None,
        },
    ),
    (
        "Behringer CMD Studio 4a",
        Messages {
            open: &[
                Message(&[0x90, 0x2a, 0x00]),
                Message(&[0x90, 0x16, 0x00]),
                Message(&[0x91, 0x4a, 0x00]),
                Message(&[0x91, 0x36, 0x00]),
                Message(&[0x92, 0x2a, 0x00]),
                Message(&[0x92, 0x16, 0x00]),
                Message(&[0x93, 0x4a, 0x00]),
                Message(&[0x93, 0x36, 0x00]),
            ],
            close: &[
                Message(&[0x90, 0x2a, 0x00]),
                Message(&[0x90, 0x16, 0x00]),
                Message(&[0x91, 0x4a, 0x00]),
                Message(&[0x91, 0x36, 0x00]),
                Message(&[0x92, 0x2a, 0x00]),
                Message(&[0x92, 0x16, 0x00]),
                Message(&[0x93, 0x4a, 0x00]),
                Message(&[0x93, 0x36, 0x00]),
            ],
            palette: &[],
            later: &[],
            keep_alive: None,
        },
    ),
];

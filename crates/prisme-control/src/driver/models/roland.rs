//! What the roland models are sent beyond their lights, and their lights' colours.

use crate::driver::messages::Messages;
use crate::driver::messages::Step::Message;

const DJ_505: Messages = Messages {
    open: &[
        Message(&[0xf0, 0x00, 0x20, 0x7f, 0x00, 0xf7]),
        Message(&[0xf0, 0x00, 0x20, 0x7f, 0x01, 0xf7]),
        Message(&[0x90, 0x08, 0x00]),
        Message(&[0x91, 0x08, 0x00]),
    ],
    close: &[],
    palette: &[
        ("#cc0000", 1),
        ("#cc4400", 10),
        ("#cc8800", 2),
        ("#cccc00", 4),
        ("#88cc00", 14),
        ("#00cc00", 5),
        ("#00cc88", 13),
        ("#00cccc", 12),
        ("#0088cc", 7),
        ("#0000cc", 3),
        ("#4400cc", 11),
        ("#8800cc", 8),
        ("#cc00cc", 6),
        ("#cc0044", 1),
        ("#ffcccc", 9),
        ("#ffffff", 15),
    ],
    later: &[],
    keep_alive: Some((500, &[0xbf, 0x64, 0x00])),
};

pub(crate) const MODELS: &[(&str, Messages)] = &[
    ("Roland DJ-505", DJ_505),
    ("Roland DJ-707M", DJ_505),
    ("Roland DJ-808", DJ_505),
    (
        "Roland DJ-202",
        Messages {
            open: &[
                Message(&[0xf0, 0x00, 0x20, 0x7f, 0x00, 0xf7]),
                Message(&[0xf0, 0x00, 0x20, 0x7f, 0x01, 0xf7]),
            ],
            close: &[],
            palette: &[],
            later: &[],
            keep_alive: None,
        },
    ),
];

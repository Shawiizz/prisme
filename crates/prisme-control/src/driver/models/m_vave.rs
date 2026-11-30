//! What the m-vave models are sent beyond their lights, and their lights' colours.

use crate::driver::messages::Messages;

pub(crate) const MODELS: &[(&str, Messages)] = &[(
    "M-Vave SMK-25 II",
    Messages {
        open: &[],
        close: &[],
        palette: &[
            ("#cc0000", 127),
            ("#cc7800", 16),
            ("#cccc00", 4),
            ("#81cc00", 19),
            ("#00cc00", 6),
            ("#00cccc", 8),
            ("#0000cc", 23),
            ("#fca6d7", 1),
            ("#cc0091", 13),
            ("#cccccc", 14),
        ],
        later: &[],
        keep_alive: None,
    },
)];

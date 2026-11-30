//! What the korg models are sent beyond their lights, and their lights' colours.

use crate::driver::messages::Messages;
use crate::driver::messages::Step::Message;

pub(crate) const MODELS: &[(&str, Messages)] = &[(
    "Korg nanoKONTROL2",
    Messages {
        open: &[Message(&[0xb0, 0x3c, 0x7f]), Message(&[0xb0, 0x3d, 0x7f]), Message(&[0xb0, 0x3e, 0x7f])],
        close: &[Message(&[0xb0, 0x3c, 0x00]), Message(&[0xb0, 0x3d, 0x00]), Message(&[0xb0, 0x3e, 0x00])],
        palette: &[],
        later: &[],
        keep_alive: None,
    },
)];

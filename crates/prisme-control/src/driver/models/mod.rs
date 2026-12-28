//! The tables of the models whose drivers send messages alone, by family.

/// The colours of pads that take two bits each of red, green and blue, `$lit` set on every value.
#[rustfmt::skip]
macro_rules! two_bits {
    ($lit:literal) => {
        &[
            ("#000055", $lit | 1), ("#0000aa", $lit | 2), ("#0000ff", $lit | 3), ("#005500", $lit | 4), ("#005555", $lit | 5), ("#0055aa", $lit | 6),
            ("#0055ff", $lit | 7), ("#00aa00", $lit | 8), ("#00aa55", $lit | 9), ("#00aaaa", $lit | 10), ("#00aaff", $lit | 11), ("#00ff00", $lit | 12),
            ("#00ff55", $lit | 13), ("#00ffaa", $lit | 14), ("#00ffff", $lit | 15), ("#550000", $lit | 16), ("#550055", $lit | 17), ("#5500aa", $lit | 18),
            ("#5500ff", $lit | 19), ("#555500", $lit | 20), ("#555555", $lit | 21), ("#5555aa", $lit | 22), ("#5555ff", $lit | 23), ("#55aa00", $lit | 24),
            ("#55aa55", $lit | 25), ("#55aaaa", $lit | 26), ("#55aaff", $lit | 27), ("#55ff00", $lit | 28), ("#55ff55", $lit | 29), ("#55ffaa", $lit | 30),
            ("#55ffff", $lit | 31), ("#aa0000", $lit | 32), ("#aa0055", $lit | 33), ("#aa00aa", $lit | 34), ("#aa00ff", $lit | 35), ("#aa5500", $lit | 36),
            ("#aa5555", $lit | 37), ("#aa55aa", $lit | 38), ("#aa55ff", $lit | 39), ("#aaaa00", $lit | 40), ("#aaaa55", $lit | 41), ("#aaaaaa", $lit | 42),
            ("#aaaaff", $lit | 43), ("#aaff00", $lit | 44), ("#aaff55", $lit | 45), ("#aaffaa", $lit | 46), ("#aaffff", $lit | 47), ("#ff0000", $lit | 48),
            ("#ff0055", $lit | 49), ("#ff00aa", $lit | 50), ("#ff00ff", $lit | 51), ("#ff5500", $lit | 52), ("#ff5555", $lit | 53), ("#ff55aa", $lit | 54),
            ("#ff55ff", $lit | 55), ("#ffaa00", $lit | 56), ("#ffaa55", $lit | 57), ("#ffaaaa", $lit | 58), ("#ffaaff", $lit | 59), ("#ffff00", $lit | 60),
            ("#ffff55", $lit | 61), ("#ffffaa", $lit | 62), ("#ffffff", $lit | 63),
        ]
    };
}

pub(super) mod american_audio;
pub(super) mod arturia;
pub(super) mod behringer;
pub(super) mod denon;
pub(super) mod dj_tech;
pub(super) mod dj_techtools;
pub(super) mod eks_hid;
pub(super) mod electrix;
pub(super) mod gemini;
pub(super) mod hercules;
pub(super) mod hercules_hid;
pub(super) mod icon;
pub(super) mod ion;
pub(super) mod keith_mcmillen;
pub(super) mod korg;
pub(super) mod m_vave;
pub(super) mod native_instruments;
pub(super) mod native_instruments_hid;
pub(super) mod novation;
pub(super) mod numark;
pub(super) mod pioneer;
pub(super) mod pioneer_hid;
pub(super) mod reloop;
pub(super) mod roland;
pub(super) mod stanton;
pub(super) mod vestax;
pub(super) mod yaeltex;

use super::messages::Messages;
use super::reports::HidModel;

/// The models of the family `name` sending messages alone.
pub(super) fn family(name: &str) -> Option<&'static [(&'static str, Messages)]> {
    match name {
        "american-audio" => Some(american_audio::MODELS),
        "arturia" => Some(arturia::MODELS),
        "behringer" => Some(behringer::MODELS),
        "denon" => Some(denon::MODELS),
        "dj-tech" => Some(dj_tech::MODELS),
        "dj-techtools" => Some(dj_techtools::MODELS),
        "electrix" => Some(electrix::MODELS),
        "gemini" => Some(gemini::MODELS),
        "hercules" => Some(hercules::MODELS),
        "icon" => Some(icon::MODELS),
        "ion" => Some(ion::MODELS),
        "keith-mcmillen" => Some(keith_mcmillen::MODELS),
        "korg" => Some(korg::MODELS),
        "m-vave" => Some(m_vave::MODELS),
        "native-instruments" => Some(native_instruments::MODELS),
        "novation" => Some(novation::MODELS),
        "numark" => Some(numark::MODELS),
        "pioneer" => Some(pioneer::MODELS),
        "reloop" => Some(reloop::MODELS),
        "roland" => Some(roland::MODELS),
        "stanton" => Some(stanton::MODELS),
        "vestax" => Some(vestax::MODELS),
        "yaeltex" => Some(yaeltex::MODELS),
        _ => None,
    }
}

/// The HID models of the family `name`.
pub(super) fn hid_family(name: &str) -> Option<&'static [(&'static str, HidModel)]> {
    match name {
        "eks-hid" => Some(eks_hid::MODELS),
        "hercules-hid" => Some(hercules_hid::MODELS),
        "native-instruments-hid" => Some(native_instruments_hid::MODELS),
        "pioneer-hid" => Some(pioneer_hid::MODELS),
        _ => None,
    }
}

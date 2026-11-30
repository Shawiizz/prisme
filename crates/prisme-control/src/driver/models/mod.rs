//! The tables of the models whose drivers send messages alone, by family.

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

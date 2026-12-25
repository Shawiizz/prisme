//! What Linux tells of its devices. The cards are ALSA's, by the names of their PCMs
//! ("hw:CARD=PCH,DEV=0" is device 0 of the card PCH); the rest, the sound built into the computer, that
//! of the programs and of Bluetooth, is the sound server's (PulseAudio, or PipeWire in its place), by
//! the names of its sinks and sources ("alsa_output.pci-0000_00_1f.3.analog-stereo").

use crate::devices::{Card, CardKind, DeviceInfo};
use std::path::Path;

/// What ALSA knows of the cards.
const CARDS: &str = "/proc/asound";

/// A device of a card, as a PCM of ALSA names it.
#[derive(Debug, PartialEq, Eq)]
struct Pcm {
    card: String,
    device: u32,
    /// It is the device itself, not one of the ways to play on it ("front:", "surround40:").
    direct: bool,
}

impl Pcm {
    /// The PCM of cpal's id `id`; none for one of no card ("default").
    fn of(id: &str) -> Option<Self> {
        let (way, rest) = id.strip_prefix("alsa:").unwrap_or(id).split_once(':')?;
        let field = |name| rest.split(',').find_map(|field| field.strip_prefix(name));
        Some(Self {
            card: card_named(field("CARD=")?),
            device: field("DEV=").and_then(|device| device.parse().ok()).unwrap_or(0),
            direct: matches!(way, "hw" | "plughw"),
        })
    }
}

/// The name of `card`, which a PCM may give by its number.
fn card_named(card: &str) -> String {
    let numbered = card.parse::<u32>().ok();
    let named = numbered.and_then(|n| std::fs::read_to_string(format!("{CARDS}/card{n}/id")).ok());
    named.map_or_else(|| card.to_owned(), |name| name.trim().to_owned())
}

/// The card of the PCM of cpal's id `id`, as ALSA tells it apart.
pub(crate) fn alsa_card(id: &str) -> Option<String> {
    Pcm::of(id).map(|pcm| format!("alsa:{}", pcm.card))
}

/// The card the PCM `id` is of, `name` its name ("HDA Intel PCH, ALC295 Analog"), and what it is
/// called there.
pub(crate) fn told_by_alsa(id: &str, name: &str) -> (Card, String) {
    let Some(pcm) = Pcm::of(id) else {
        return (Card { id: id.into(), name: name.into(), kind: CardKind::Virtual }, name.into());
    };
    let usb = Path::new(CARDS).join(&pcm.card).join("usbid").exists();
    let kind = if usb { CardKind::Plugged } else { CardKind::BuiltIn };
    let (card, label) = name.split_once(", ").unwrap_or((name, name));
    (Card { id: format!("alsa:{}", pcm.card), name: card.into(), kind }, label.into())
}

/// The card of the sink or source of cpal's id `id`, by its name: what it is of ("alsa_output"), its
/// card ("usb-Pioneer_DJ_DDJ-FLX4-00"), and the way the card is used ("analog-stereo"). None for one
/// of no card.
pub(crate) fn served_card(id: &str) -> Option<&str> {
    let name = id.split_once(':').map_or(id, |(_, name)| name);
    let (of, rest) = name.split_once('.')?;
    let hardware = of.starts_with("alsa_") || of.starts_with("bluez_");
    hardware.then(|| rest.rsplit_once('.').map_or(rest, |(card, _)| card))
}

/// The card the sink or source `id` is of, `name` its name, and what it is called there.
pub(crate) fn told_by_the_server(id: &str, name: &str) -> (Card, String) {
    let of_a_program = !id.contains("bluez_");
    let kind = match served_card(id) {
        None => CardKind::Virtual,
        Some(card) if of_a_program && !card.starts_with("usb-") => CardKind::BuiltIn,
        Some(_) => CardKind::Plugged,
    };
    let card = served_card(id).unwrap_or(id).to_owned();
    (Card { id: card, name: name.into(), kind }, name.into())
}

/// Each device of the cards ALSA lists once, by the PCM that has the most of its channels.
fn once_each(listed: Vec<DeviceInfo>) -> Vec<DeviceInfo> {
    let mut kept: Vec<(Option<Pcm>, DeviceInfo)> = Vec::new();
    for info in listed {
        let pcm = Pcm::of(&info.id);
        if pcm.as_ref().is_some_and(|pcm| !pcm.direct) {
            continue;
        }
        let same = |(other, i): &&mut (Option<Pcm>, DeviceInfo)| {
            pcm.is_some() && *other == pcm && i.kind == info.kind
        };
        match kept.iter_mut().find(same) {
            Some((_, other)) if info.channels > other.channels => *other = info,
            Some(_) => {}
            None => kept.push((pcm, info)),
        }
    }
    kept.into_iter().map(|(_, info)| info).collect()
}

/// What there is, from what ALSA lists and what the sound server has (`served`): a card plugged in is
/// reached by itself, with all its channels, and the rest through the server, as the other programs
/// reach it. Without a server, all is ALSA's.
pub(crate) fn whole(listed: Vec<DeviceInfo>, served: Vec<DeviceInfo>) -> Vec<DeviceInfo> {
    let mut whole = once_each(listed);
    if served.is_empty() {
        return whole;
    }
    whole.retain(|i| i.card.kind == CardKind::Plugged);
    let cards: Vec<String> = whole.iter().map(|i| i.card.name.to_lowercase()).collect();
    // a sink has a source that hears what is played on it
    let apart = |i: &DeviceInfo| {
        let name = i.name.to_lowercase();
        !i.id.ends_with(".monitor") && !cards.iter().any(|card| name.contains(card))
    };
    whole.extend(served.into_iter().filter(apart));
    whole
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::devices::{Backend, DeviceKind};
    use DeviceKind::{Input, Output};

    fn info(id: &str, card: &str, at: CardKind, kind: DeviceKind, channels: u16) -> DeviceInfo {
        DeviceInfo {
            id: id.into(),
            name: card.into(),
            label: card.into(),
            card: Card { id: card.into(), name: card.into(), kind: at },
            kind,
            backend: Backend::Alsa,
            channels,
            sample_rate: 48_000,
            buffer_range: None,
            is_default: false,
        }
    }

    fn ids(listed: &[DeviceInfo]) -> Vec<&str> {
        listed.iter().map(|i| i.id.as_str()).collect()
    }

    #[test]
    fn a_pcm_tells_its_card_and_its_device_and_whether_it_is_the_device_itself() {
        let pcm = |card: &str, device, direct| Some(Pcm { card: card.into(), device, direct });
        assert_eq!(Pcm::of("alsa:hw:CARD=PCH,DEV=3"), pcm("PCH", 3, true));
        assert_eq!(Pcm::of("alsa:plughw:CARD=PCH,DEV=3"), pcm("PCH", 3, true));
        assert_eq!(Pcm::of("alsa:sysdefault:CARD=PCH"), pcm("PCH", 0, false));
        assert_eq!((Pcm::of("alsa:default"), Pcm::of("alsa:pipewire")), (None, None));
    }

    #[test]
    fn a_device_of_a_card_is_named_after_it() {
        let (card, label) = told_by_alsa("alsa:hw:CARD=PCH,DEV=3", "HDA Intel PCH, HDMI 0");
        assert_eq!(
            (card.name.as_str(), card.kind, label.as_str()),
            ("HDA Intel PCH", CardKind::BuiltIn, "HDMI 0")
        );
        let (default, label) = told_by_alsa("alsa:default", "Default Audio Device");
        assert_eq!((default.kind, label.as_str()), (CardKind::Virtual, "Default Audio Device"));
    }

    #[test]
    fn the_server_names_a_sink_by_where_it_is() {
        let of = |id: &str| {
            let (card, _) = told_by_the_server(id, "any");
            (card.id, card.kind)
        };
        let usb = ("usb-Pioneer_DJ_DDJ-FLX4-00".to_owned(), CardKind::Plugged);
        assert_eq!(of("pulseaudio:alsa_output.usb-Pioneer_DJ_DDJ-FLX4-00.analog-stereo"), usb);
        assert_eq!(of("pulseaudio:alsa_input.usb-Pioneer_DJ_DDJ-FLX4-00.analog-stereo"), usb, "one card");
        let built_in = of("pulseaudio:alsa_output.pci-0000_00_1f.3.hdmi-stereo");
        assert_eq!(built_in, ("pci-0000_00_1f.3".to_owned(), CardKind::BuiltIn));
        let headset = of("pulseaudio:bluez_output.AA_BB_CC_DD_EE_FF.1");
        assert_eq!(headset, ("AA_BB_CC_DD_EE_FF".to_owned(), CardKind::Plugged));
        let program = of("pulseaudio:easyeffects_sink");
        assert_eq!(program, ("pulseaudio:easyeffects_sink".to_owned(), CardKind::Virtual));
    }

    #[test]
    fn each_device_of_a_card_is_there_once_with_the_most_of_its_channels() {
        use CardKind::{BuiltIn, Plugged, Virtual};
        let listed = vec![
            info("alsa:default", "Default", Virtual, Output, 2),
            info("alsa:surround40:CARD=FLX4,DEV=0", "DDJ-FLX4", Plugged, Output, 4),
            info("alsa:plughw:CARD=FLX4,DEV=0", "DDJ-FLX4", Plugged, Output, 2),
            info("alsa:hw:CARD=FLX4,DEV=0", "DDJ-FLX4", Plugged, Output, 4),
            info("alsa:hw:CARD=FLX4,DEV=0", "DDJ-FLX4", Plugged, Input, 2),
            info("alsa:hw:CARD=PCH,DEV=0", "HDA Intel PCH", BuiltIn, Output, 2),
            info("alsa:plughw:CARD=PCH,DEV=0", "HDA Intel PCH", BuiltIn, Output, 2),
            info("alsa:hw:CARD=PCH,DEV=3", "HDA Intel PCH", BuiltIn, Output, 2),
        ];
        let flx4 = ["alsa:hw:CARD=FLX4,DEV=0", "alsa:hw:CARD=FLX4,DEV=0"];
        let alone = whole(listed.clone(), Vec::new());
        let own = ["alsa:hw:CARD=PCH,DEV=0", "alsa:hw:CARD=PCH,DEV=3"];
        assert_eq!(ids(&alone), [&["alsa:default"], &flx4[..], &own].concat(), "without a sound server");

        let served = |id: &str, name: &str, at| info(id, name, at, Output, 2);
        let beside = whole(
            listed,
            vec![
                served("alsa_output.usb-DDJ-FLX4-00.analog-stereo", "DDJ-FLX4 Analog Stereo", Plugged),
                served("alsa_output.pci-0000_00_1f.3.analog-stereo", "Built-in Audio", BuiltIn),
                served("alsa_output.pci-0000_00_1f.3.analog-stereo.monitor", "Monitor of it", BuiltIn),
                served("virtual_cable", "Virtual cable", Virtual),
                served("bluez_output.AA_BB.1", "WH-1000XM4", Plugged),
            ],
        );
        let others = ["alsa_output.pci-0000_00_1f.3.analog-stereo", "virtual_cable", "bluez_output.AA_BB.1"];
        assert_eq!(ids(&beside), [&flx4[..], &others].concat(), "the card whole, the rest by the server");
    }

    #[test]
    fn a_card_alsa_could_not_read_is_the_servers() {
        let flx4 =
            info("alsa_output.usb-DDJ-FLX4-00.x", "DDJ-FLX4 Analog Stereo", CardKind::Plugged, Output, 2);
        assert_eq!(ids(&whole(Vec::new(), vec![flx4])), ["alsa_output.usb-DDJ-FLX4-00.x"]);
    }
}

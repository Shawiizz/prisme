//! Telling the names of the same hardware apart from those of others.

use prisme_audio_io::{base_device_name, plain_device_name};

/// Words that name a driver or a kind of device more than a model.
const DRIVER_WORDS: [&str; 8] = ["asio", "driver", "audio", "usb", "sound", "device", "interface", "virtual"];

/// Whether the cards named `a` and `b` are one model: the same name wherever they are plugged,
/// or one inside the other ("UMC404HD 192k", "USB Audio (UMC404HD 192k)").
pub fn same_card(a: &str, b: &str) -> bool {
    let (a, b) = (base_device_name(a), base_device_name(b));
    let (short, long) = if a.len() <= b.len() { (&a, &b) } else { (&b, &a) };
    short.len() >= 3 && long.contains(short.as_str())
}

/// How many words of the name of the driver `driver` begin one of the card's, `card`: the more, the
/// likelier it is the card's own ("UMC ASIO Driver", "UMC404HD 192k": one).
pub fn words_shared(driver: &str, card: &str) -> usize {
    let words = |name: &str| -> Vec<String> {
        let lower = name.to_lowercase();
        lower
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| w.len() >= 3 && !DRIVER_WORDS.contains(w))
            .map(str::to_owned)
            .collect()
    };
    let card = words(card);
    words(driver).iter().filter(|w| card.iter().any(|c| c.starts_with(w.as_str()))).count()
}

/// Whether the driver named `driver` is likely the card `card`'s own.
pub fn driver_of(driver: &str, card: &str) -> bool {
    same_card(driver, card) || words_shared(driver, card) > 0
}

/// Whether a controller of a model whose MIDI ports hold `ports` comes with the card named
/// `card`: the card's name holds one of them.
pub fn comes_with(ports: &[String], card: &str) -> bool {
    let card = base_device_name(card);
    ports.iter().map(|p| base_device_name(p)).any(|p| p.len() >= 3 && card.contains(p.as_str()))
}

/// A MIDI port's name without what the system adds to it: the numbers Windows puts in, the address
/// ALSA ends it with ("DDJ-400 MIDI 1 24:0").
pub fn port_name(port: &str) -> String {
    let number = |n: &str| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit());
    let address =
        |end: &str| end.split_once(':').is_some_and(|(client, port)| number(client) && number(port));
    let name = port.rsplit_once(' ').filter(|(_, end)| address(end)).map_or(port, |(name, _)| name);
    plain_device_name(name)
}

/// What the controller on `port` is called, on every system: ALSA has the name of the device before
/// that of its port ("DDJ-400:DDJ-400 MIDI 1").
pub fn controller_name(port: &str) -> String {
    let name = port_name(port);
    match name.split_once(':') {
        Some((device, port)) if port.starts_with(device) => device.to_owned(),
        _ => name,
    }
}

/// A name as it is sorted: its numbers by their values ("OUT 3-4" before "OUT 11-12").
pub fn natural(name: &str) -> Vec<(String, u64)> {
    let mut parts: Vec<(String, u64)> = vec![Default::default()];
    let mut in_a_number = false;
    for c in name.to_lowercase().chars() {
        let digit = c.to_digit(10);
        if digit.is_none() && in_a_number {
            parts.push(Default::default());
        }
        in_a_number = digit.is_some();
        let (word, number) = parts.last_mut().expect("there is always one");
        match digit {
            Some(digit) => *number = number.saturating_mul(10).saturating_add(digit.into()),
            None => word.push(c),
        }
    }
    parts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_sorted_by_their_numbers() {
        let mut names = ["OUT 11-12", "Speakers", "out 3-4", "OUT 1-2"];
        names.sort_by_cached_key(|name| natural(name));
        assert_eq!(names, ["OUT 1-2", "out 3-4", "OUT 11-12", "Speakers"]);
    }

    #[test]
    fn a_controller_is_called_the_same_on_every_system() {
        let ports =
            ["DDJ-FLX4", "2- DDJ-FLX4", "DDJ-FLX4:DDJ-FLX4 MIDI 1 24:0", "DDJ-FLX4:DDJ-FLX4 MIDI 1 28:0"];
        assert_eq!(ports.map(controller_name), ["DDJ-FLX4"; 4]);
        assert_eq!(controller_name("Traktor Kontrol S4 [17cc:1320]"), "Traktor Kontrol S4 [17cc:1320]");
        assert_eq!(port_name("DDJ-400 MIDI 1 24:0"), "DDJ-400 MIDI 1");
    }

    #[test]
    fn a_model_is_the_same_wherever_it_is_plugged() {
        assert!(same_card("UMC404HD 192k", "USB Audio (UMC404HD 192k)"));
        assert!(same_card("Speakers (2- SL3)", "Speakers (SL3)"));
        assert!(!same_card("UMC404HD 192k", "Speakers"));
        assert!(!same_card("ab", "abc"), "too short to tell");
    }

    #[test]
    fn a_driver_is_a_cards_own_by_a_word_of_its_name() {
        assert!(driver_of("UMC ASIO Driver", "UMC404HD 192k"));
        assert!(!driver_of("Realtek ASIO", "UMC404HD 192k"));
        assert!(!driver_of("ASIO Driver", "UMC404HD 192k"), "only words that name no driver count");
        assert!(!driver_of("Voicemeeter Virtual ASIO", "VB-Audio Virtual Cable"));
        let s4 = |driver| words_shared(driver, "Traktor Kontrol S4 MK3 (WDM)");
        assert!(s4("Traktor Kontrol S4 MK3") > 0 && s4("Traktor Audio 6") > 0);
        assert!(s4("Traktor Kontrol S4 MK3") > s4("Traktor Audio 6"), "the nearest name");
    }

    #[test]
    fn a_controller_comes_with_the_card_that_holds_its_port_name() {
        let ports = vec!["DDJ-FLX4".to_owned()];
        assert!(comes_with(&ports, "AlphaTheta DDJ-FLX4"));
        assert!(comes_with(&ports, "Speakers (2- ddj-flx4)"));
        assert!(!comes_with(&ports, "UMC404HD 192k"));
        assert!(!comes_with(&[], "UMC404HD"));
    }
}

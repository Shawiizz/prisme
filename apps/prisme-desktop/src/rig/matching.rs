//! Telling the names of the same hardware apart from those of others.

use prisme_audio_io::base_device_name;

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

#[cfg(test)]
mod tests {
    use super::*;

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

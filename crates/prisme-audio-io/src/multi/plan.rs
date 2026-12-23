//! What a request for several devices asks, settled before any of them is opened: how it is
//! carried out, which devices can go together, the rate they all run at, and where the channels
//! of each fall among the others'.

use super::{Endpoint, MultiSettings, Side};
use crate::devices::{told_same_card, Backend, DeviceKind, DeviceRef};
use crate::stream::StreamSettings;
use crate::AudioError;
use cpal::{SampleFormat, SupportedStreamConfig, SupportedStreamConfigRange};

/// The backends that drive their device on their own: nothing else runs beside them.
fn alone(backend: Backend) -> bool {
    matches!(backend, Backend::Usb | Backend::WasapiExclusive)
}

/// Whether two devices, of the backends `a` and `b`, can be opened together by
/// [`start_multi`](crate::start_multi). The USB cards ([`Backend::Usb`]) and the devices held alone
/// ([`Backend::WasapiExclusive`]) drive their device on their own: they only run by themselves.
/// What else keeps devices apart depends on which devices they are, and [`check_settings`] tells:
/// a device opens once, and ASIO loads one driver at a time.
pub fn can_open_together(a: Backend, b: Backend) -> bool {
    !alone(a) && !alone(b)
}

/// Whether [`start_multi`](crate::start_multi) can open `settings`, from what they say alone:
/// nothing is opened, no driver loaded, the system asked nothing. The error is the first thing that
/// stops them: no output ([`AudioError::NoOutputDevice`]), a backend that runs on its own beside
/// another device ([`AudioError::NotWithOtherDevices`]), a device listed twice
/// ([`AudioError::DeviceTwice`]), two ASIO drivers ([`AudioError::OneAsioDriver`]).
///
/// What only the devices tell is left to `start_multi`: a device left to the default one, the rates,
/// and whether a Windows output and an input are one card, which are taken here for one (an output
/// and an input held alone pass, and fail there if they are of two cards). To choose among the
/// devices of a plan, add them one by one and keep those that pass.
pub fn check_settings(settings: &MultiSettings) -> Result<(), AudioError> {
    route(settings, |backend, output, input| told_same_card(backend, output, input).unwrap_or(true)).map(drop)
}

/// How a request is carried out.
#[derive(Debug)]
pub(super) enum Route {
    /// By [`crate::start`]: one device, or one card.
    Stream(StreamSettings),
    /// By the first output, the main device, and bridges to the others.
    Several,
}

/// How `settings` are carried out, or what stops them, `same_card` telling whether an output and
/// an input of a backend are sides of one card.
pub(super) fn route(
    settings: &MultiSettings,
    same_card: impl Fn(Backend, &DeviceRef, &DeviceRef) -> bool,
) -> Result<Route, AudioError> {
    if settings.outputs.is_empty() {
        return Err(AudioError::NoOutputDevice);
    }
    if let Some(single) = single(settings, same_card) {
        return Ok(Route::Stream(single));
    }
    check_backends(settings)?;
    check_found(&requested(settings))?;
    Ok(Route::Several)
}

/// The one output and the one input of `settings`, as [`crate::start`] takes them, when that is all
/// they ask for: the input a side of the output's card (for ASIO, JACK and USB, of its driver
/// device). An input left to the default device is not one: `start` has no way to say so.
fn single(
    settings: &MultiSettings,
    same_card: impl Fn(Backend, &DeviceRef, &DeviceRef) -> bool,
) -> Option<StreamSettings> {
    let [output] = settings.outputs.as_slice() else { return None };
    let input = match settings.inputs.as_slice() {
        [] => None,
        [input] if input.backend == output.backend && one_card(output, input, same_card) => Some(input),
        _ => return None,
    };
    Some(StreamSettings {
        backend: output.backend,
        output_device: output.device.clone(),
        input_device: input.and_then(|input| input.device.clone()),
        buffer_frames: output.buffer_frames,
    })
}

fn one_card(
    output: &Endpoint,
    input: &Endpoint,
    same_card: impl Fn(Backend, &DeviceRef, &DeviceRef) -> bool,
) -> bool {
    match (&output.device, &input.device) {
        (Some(output_device), Some(input_device)) => same_card(output.backend, output_device, input_device),
        _ => false,
    }
}

/// Which of `inputs` (their backends and devices) the main output reads as its own, if any: the
/// first that is a side of its card, which runs on its clock. One ring brings an input in, so one is.
pub(super) fn native_input(
    main: (Backend, &DeviceRef),
    inputs: &[(Backend, &DeviceRef)],
    same_card: impl Fn(Backend, &DeviceRef, &DeviceRef) -> bool,
) -> Option<usize> {
    inputs.iter().position(|&(backend, device)| backend == main.0 && same_card(backend, main.1, device))
}

/// The first backend of `settings` that cannot run beside another device.
fn check_backends(settings: &MultiSettings) -> Result<(), AudioError> {
    match settings.outputs.iter().chain(&settings.inputs).map(|e| e.backend).find(|&b| alone(b)) {
        Some(backend) => Err(AudioError::NotWithOtherDevices(backend)),
        None => Ok(()),
    }
}

/// An endpoint, found: what tells it from the others.
#[derive(Debug, Clone)]
pub(super) struct Found {
    pub backend: Backend,
    pub kind: DeviceKind,
    /// Empty for a device left to the default one, which is not known yet.
    pub id: String,
    pub name: String,
}

/// The endpoints of `settings` as they are asked for.
fn requested(settings: &MultiSettings) -> Vec<Found> {
    let found = |kind| {
        move |endpoint: &Endpoint| Found {
            backend: endpoint.backend,
            kind,
            id: endpoint.device.as_ref().map(|device| device.id.clone()).unwrap_or_default(),
            name: endpoint.device.as_ref().map_or_else(|| "default device".to_owned(), |d| d.name.clone()),
        }
    };
    let outputs = settings.outputs.iter().map(found(DeviceKind::Output));
    outputs.chain(settings.inputs.iter().map(found(DeviceKind::Input))).collect()
}

/// Whether the devices found can be opened together: a device opens once, and ASIO loads one
/// driver at a time.
pub(super) fn check_found(found: &[Found]) -> Result<(), AudioError> {
    for (n, device) in found.iter().enumerate() {
        let twice = found[..n]
            .iter()
            .any(|d| (d.backend, d.kind, &d.id) == (device.backend, device.kind, &device.id));
        if twice {
            return Err(AudioError::DeviceTwice(device.name.clone()));
        }
    }
    let mut drivers = found.iter().filter(|d| d.backend == Backend::Asio && !d.id.is_empty());
    if let Some(first) = drivers.next() {
        if let Some(other) = drivers.find(|d| d.id != first.id) {
            return Err(AudioError::OneAsioDriver { first: first.name.clone(), second: other.name.clone() });
        }
    }
    Ok(())
}

/// What a device offers to be opened with.
#[derive(Debug, Clone)]
pub(super) struct Offer {
    /// The configurations to try, the one preferred first.
    pub configs: Vec<SupportedStreamConfig>,
    /// What else it takes.
    pub ranges: Vec<SupportedStreamConfigRange>,
}

impl Offer {
    pub(super) fn rate(&self) -> u32 {
        self.configs.first().map_or(0, SupportedStreamConfig::sample_rate)
    }

    /// The configurations to try at `rate`, the preferred first.
    pub(super) fn at(&self, rate: u32) -> Vec<SupportedStreamConfig> {
        self.configs.iter().filter_map(|config| config_at(config, &self.ranges, rate)).collect()
    }

    fn takes(&self, rate: u32) -> bool {
        self.configs.iter().any(|config| config_at(config, &self.ranges, rate).is_some())
    }
}

/// `config` at `rate`: as it is where it runs there already, else as the device takes it, with the
/// same channels, in a format the streams can carry.
pub(super) fn config_at(
    config: &SupportedStreamConfig,
    ranges: &[SupportedStreamConfigRange],
    rate: u32,
) -> Option<SupportedStreamConfig> {
    if config.sample_rate() == rate {
        return Some(*config);
    }
    let taking = |format: Option<SampleFormat>| {
        ranges
            .iter()
            .filter(|range| range.channels() == config.channels())
            .filter(|range| {
                carried(range.sample_format()) && format.is_none_or(|f| range.sample_format() == f)
            })
            .find_map(|range| range.try_with_sample_rate(rate))
    };
    taking(Some(config.sample_format())).or_else(|| taking(None))
}

/// The sample formats `formats` builds streams in.
fn carried(format: SampleFormat) -> bool {
    matches!(format, SampleFormat::F32 | SampleFormat::I32 | SampleFormat::I24 | SampleFormat::I16)
}

/// The rate all the devices run at: the main device's own, else the first the others run at that
/// they all take. The first of `offers` is the main device.
pub(super) fn common_rate(offers: &[Offer]) -> Option<u32> {
    let mut candidates = Vec::new();
    for offer in offers {
        if !candidates.contains(&offer.rate()) {
            candidates.push(offer.rate());
        }
    }
    candidates.into_iter().find(|&rate| offers.iter().all(|offer| offer.takes(rate)))
}

/// The error for the devices that have no rate in common: the first that does not take the main
/// device's. `names` and `kinds` tell the endpoints of `offers`.
pub(super) fn mismatch(offers: &[Offer], kinds: &[DeviceKind], names: &[String]) -> AudioError {
    let main = offers.first().map_or(0, Offer::rate);
    let apart = (1..offers.len()).find(|&n| !offers[n].takes(main)).unwrap_or(0);
    let rate = offers.get(apart).map_or(0, Offer::rate);
    match kinds.get(apart) {
        Some(DeviceKind::Input) => AudioError::SampleRateMismatch { input: rate, output: main },
        _ => AudioError::OutputRateMismatch {
            device: names.get(apart).cloned().unwrap_or_default(),
            rate,
            main,
        },
    }
}

/// Where each endpoint's channels fall among those of all of them, one after the other.
pub(super) fn sides(channels: &[usize]) -> Vec<Side> {
    channels
        .iter()
        .scan(0, |offset, &count| {
            let side = Side { offset: *offset, channels: count };
            *offset += count;
            Some(side)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::DeviceRef;
    use cpal::SupportedBufferSize;

    fn config(channels: u16, rate: u32, format: SampleFormat) -> SupportedStreamConfig {
        SupportedStreamConfig::new(channels, rate, SupportedBufferSize::Unknown, format)
    }

    fn range(channels: u16, min: u32, max: u32, format: SampleFormat) -> SupportedStreamConfigRange {
        SupportedStreamConfigRange::new(channels, min, max, SupportedBufferSize::Unknown, format)
    }

    /// A device that runs at `rate` and takes only that, as a capture does.
    fn native(rate: u32) -> Offer {
        Offer { configs: vec![config(2, rate, SampleFormat::F32)], ranges: Vec::new() }
    }

    /// A device that takes any of the rates from 8 to 192 kHz, as a shared output does.
    fn converting(rate: u32) -> Offer {
        Offer {
            configs: vec![config(2, rate, SampleFormat::F32)],
            ranges: vec![range(2, 8_000, 192_000, SampleFormat::F32)],
        }
    }

    fn found(backend: Backend, kind: DeviceKind, id: &str) -> Found {
        Found { backend, kind, id: id.into(), name: format!("{id} name") }
    }

    fn device(id: &str, card: &str) -> DeviceRef {
        DeviceRef { id: id.into(), name: card.into() }
    }

    /// An endpoint on the device `id`, of the card `card`: in these tests the name tells the card.
    fn on(backend: Backend, id: &str, card: &str) -> Endpoint {
        Endpoint { backend, device: Some(device(id, card)), buffer_frames: None }
    }

    fn default_of(backend: Backend) -> Endpoint {
        Endpoint { backend, device: None, buffer_frames: None }
    }

    fn settings(outputs: &[Endpoint], inputs: &[Endpoint]) -> MultiSettings {
        MultiSettings { outputs: outputs.to_vec(), inputs: inputs.to_vec() }
    }

    /// What the system would tell of two Windows endpoints: the same card, when named alike.
    fn by_name(_: Backend, output: &DeviceRef, input: &DeviceRef) -> bool {
        output.name == input.name
    }

    /// How the settings are carried out: `start` for one device, or the bridges.
    fn carried(
        settings: &MultiSettings,
        same_card: impl Fn(Backend, &DeviceRef, &DeviceRef) -> bool,
    ) -> &'static str {
        match route(settings, same_card) {
            Ok(Route::Stream(_)) => "start",
            Ok(Route::Several) => "bridges",
            Err(AudioError::NotWithOtherDevices(_)) => "alone",
            Err(AudioError::DeviceTwice(_)) => "twice",
            Err(AudioError::OneAsioDriver { .. }) => "asio",
            Err(_) => "refused",
        }
    }

    #[test]
    fn one_output_alone_goes_to_start_whatever_the_backend() {
        for backend in Backend::ALL {
            assert_eq!(carried(&settings(&[on(backend, "a", "A")], &[]), by_name), "start", "{backend}");
        }
        assert_eq!(carried(&settings(&[default_of(Backend::SYSTEM)], &[]), by_name), "start");
    }

    #[test]
    fn an_input_of_the_outputs_card_goes_with_it_to_start() {
        let wanted = settings(&[on(Backend::Wasapi, "out", "FLX4")], &[on(Backend::Wasapi, "in", "FLX4")]);
        let Ok(Route::Stream(single)) = route(&wanted, by_name) else { panic!("not for start") };
        assert_eq!(single.backend, Backend::Wasapi);
        assert_eq!(single.output_device, Some(device("out", "FLX4")));
        assert_eq!(single.input_device, Some(device("in", "FLX4")));
    }

    #[test]
    fn an_input_of_another_card_of_the_same_backend_goes_through_a_bridge() {
        let wanted =
            settings(&[on(Backend::Wasapi, "out", "FLX4")], &[on(Backend::Wasapi, "in", "UMC404HD")]);
        assert_eq!(carried(&wanted, by_name), "bridges");
    }

    #[test]
    fn the_card_is_told_by_the_system_of_each_backend() {
        use crate::devices::same_card;
        // ALSA: the card of a PCM; Core Audio: a device is both directions; Android: the name
        let alsa = |card: &str| on(Backend::Alsa, &format!("alsa:hw:CARD={card},DEV=0"), card);
        assert_eq!(carried(&settings(&[alsa("UMC")], &[alsa("UMC")]), same_card), "start");
        assert_eq!(carried(&settings(&[alsa("FLX4")], &[alsa("UMC")]), same_card), "bridges");
        let core = |id: &str| on(Backend::CoreAudio, id, id);
        assert_eq!(carried(&settings(&[core("a")], &[core("a")]), same_card), "start");
        assert_eq!(carried(&settings(&[core("a")], &[core("b")]), same_card), "bridges");
        let out = on(Backend::AAudio, "12", "UMC404HD 192k");
        let input = |card: &str| on(Backend::AAudio, "17", card);
        assert_eq!(
            carried(&settings(std::slice::from_ref(&out), &[input("UMC404HD 192k")]), same_card),
            "start"
        );
        assert_eq!(carried(&settings(&[out], &[input("DDJ-FLX4")]), same_card), "bridges");
    }

    #[test]
    fn another_backend_or_a_device_left_to_the_default_is_never_one_card() {
        let output = on(Backend::Wasapi, "out", "UMC");
        let all =
            |outputs: &[Endpoint], inputs: &[Endpoint]| carried(&settings(outputs, inputs), |_, _, _| true);
        assert_eq!(all(std::slice::from_ref(&output), &[on(Backend::Asio, "umc", "UMC")]), "bridges");
        assert_eq!(
            all(std::slice::from_ref(&output), &[default_of(Backend::Wasapi)]),
            "bridges",
            "start has no default input"
        );
        assert_eq!(all(&[default_of(Backend::Wasapi)], &[on(Backend::Wasapi, "in", "UMC")]), "bridges");
        assert_eq!(
            all(
                std::slice::from_ref(&output),
                &[on(Backend::Wasapi, "in", "UMC"), on(Backend::Wasapi, "in2", "UMC")]
            ),
            "bridges"
        );
        assert_eq!(all(&[output.clone(), on(Backend::Wasapi, "b", "B")], &[]), "bridges");
        assert_eq!(all(&[], &[]), "refused");
    }

    #[test]
    fn asio_is_one_driver_for_both_directions_and_one_driver_at_a_time() {
        use crate::devices::same_card;
        let umc = |id: &str| on(Backend::Asio, id, "UMC");
        assert_eq!(carried(&settings(&[umc("umc")], &[umc("umc")]), same_card), "start");
        assert_eq!(carried(&settings(&[umc("umc")], &[umc("flx")]), same_card), "asio", "two drivers");
        assert_eq!(
            carried(&settings(&[umc("umc"), on(Backend::Wasapi, "w", "W")], &[umc("flx")]), same_card),
            "asio"
        );
        // a driver left to the default may be the other: the drivers are not told apart
        assert_eq!(carried(&settings(&[umc("umc"), default_of(Backend::Asio)], &[]), same_card), "bridges");
    }

    #[test]
    fn a_usb_card_runs_by_itself_with_its_own_inputs() {
        use crate::devices::same_card;
        let card = |id: &str| on(Backend::Usb, id, id);
        assert_eq!(carried(&settings(&[card("umc")], &[card("umc")]), same_card), "start");
        assert_eq!(carried(&settings(&[card("umc")], &[card("flx")]), same_card), "alone");
        assert_eq!(
            carried(&settings(&[card("umc"), on(Backend::Wasapi, "w", "W")], &[]), same_card),
            "alone"
        );
        assert_eq!(carried(&settings(&[on(Backend::Wasapi, "w", "W")], &[card("umc")]), same_card), "alone");
    }

    #[test]
    fn a_device_held_alone_runs_by_itself_with_the_inputs_of_its_card() {
        let held = |id: &str, card: &str| on(Backend::WasapiExclusive, id, card);
        assert_eq!(carried(&settings(&[held("out", "FLX4")], &[held("in", "FLX4")]), by_name), "start");
        assert_eq!(carried(&settings(&[held("out", "FLX4")], &[held("in", "UMC")]), by_name), "alone");
        assert_eq!(
            carried(&settings(&[held("out", "FLX4")], &[on(Backend::Wasapi, "in", "UMC")]), by_name),
            "alone"
        );
        assert_eq!(carried(&settings(&[held("a", "A"), held("b", "B")], &[]), by_name), "alone");
    }

    #[test]
    fn a_device_opens_once_but_may_be_both_an_output_and_an_input() {
        use DeviceKind::{Input, Output};
        let ok = [found(Backend::Wasapi, Output, "a"), found(Backend::Wasapi, Input, "a")];
        assert!(check_found(&ok).is_ok());
        let twice = [
            found(Backend::Wasapi, Output, "a"),
            found(Backend::Wasapi, Output, "b"),
            found(Backend::Wasapi, Output, "a"),
        ];
        assert!(matches!(check_found(&twice), Err(AudioError::DeviceTwice(name)) if name == "a name"));
        let inputs = [found(Backend::Wasapi, Input, "a"), found(Backend::Wasapi, Input, "a")];
        assert!(matches!(check_found(&inputs), Err(AudioError::DeviceTwice(_))));
        // the same id on two backends is two devices
        let apart = [found(Backend::Wasapi, Output, "a"), found(Backend::Asio, Output, "a")];
        assert!(check_found(&apart).is_ok());
    }

    #[test]
    fn two_devices_left_to_the_default_are_one_device_twice() {
        let twice = settings(&[default_of(Backend::Wasapi), default_of(Backend::Wasapi)], &[]);
        assert!(
            matches!(route(&twice, by_name), Err(AudioError::DeviceTwice(name)) if name == "default device")
        );
        let apart = settings(
            &[default_of(Backend::Wasapi), on(Backend::Wasapi, "a", "A")],
            &[default_of(Backend::Wasapi)],
        );
        assert_eq!(carried(&apart, by_name), "bridges");
    }

    #[test]
    fn asio_loads_one_driver_at_a_time() {
        use DeviceKind::{Input, Output};
        let duplex = [found(Backend::Asio, Output, "umc"), found(Backend::Asio, Input, "umc")];
        assert!(check_found(&duplex).is_ok());
        let two = [
            found(Backend::Asio, Output, "umc"),
            found(Backend::Wasapi, Output, "flx"),
            found(Backend::Asio, Input, "flx"),
        ];
        assert!(matches!(
            check_found(&two),
            Err(AudioError::OneAsioDriver { first, second }) if first == "umc name" && second == "flx name"
        ));
    }

    #[test]
    fn the_settings_are_checked_before_anything_is_opened() {
        let wasapi = |id: &str, card: &str| on(Backend::Wasapi, id, card);
        let flx_and_umc = settings(&[wasapi("flx-out", "FLX4")], &[wasapi("umc-in", "UMC404HD")]);
        assert!(check_settings(&flx_and_umc).is_ok());
        let more = settings(&[wasapi("a", "A"), wasapi("b", "B")], &[wasapi("c", "C"), wasapi("d", "D")]);
        assert!(check_settings(&more).is_ok());
        assert!(matches!(check_settings(&MultiSettings::default()), Err(AudioError::NoOutputDevice)));
        assert!(matches!(
            check_settings(&settings(&[wasapi("a", "A"), wasapi("a", "A")], &[])),
            Err(AudioError::DeviceTwice(_))
        ));
        let asio = |id: &str| on(Backend::Asio, id, id);
        assert!(check_settings(&settings(&[asio("umc")], &[asio("umc")])).is_ok());
        assert!(matches!(
            check_settings(&settings(&[asio("umc")], &[asio("flx")])),
            Err(AudioError::OneAsioDriver { .. })
        ));
        let usb = |id: &str| on(Backend::Usb, id, id);
        assert!(check_settings(&settings(&[usb("umc")], &[usb("umc")])).is_ok());
        assert!(matches!(
            check_settings(&settings(&[usb("umc")], &[usb("flx")])),
            Err(AudioError::NotWithOtherDevices(Backend::Usb))
        ));
        assert!(matches!(
            check_settings(&settings(&[wasapi("a", "A")], &[usb("umc")])),
            Err(AudioError::NotWithOtherDevices(Backend::Usb))
        ));
    }

    #[test]
    fn what_only_the_system_tells_is_left_to_it() {
        // a held output and input pass as one card, which start_multi settles with the system
        let held = |id: &str| on(Backend::WasapiExclusive, id, id);
        assert!(check_settings(&settings(&[held("out")], &[held("in")])).is_ok());
        assert!(matches!(
            check_settings(&settings(&[held("a"), held("b")], &[])),
            Err(AudioError::NotWithOtherDevices(Backend::WasapiExclusive))
        ));
    }

    #[test]
    fn the_backends_that_run_by_themselves_open_with_none_other() {
        let all = Backend::ALL;
        for a in all {
            for b in all {
                let alone = |backend| matches!(backend, Backend::Usb | Backend::WasapiExclusive);
                assert_eq!(can_open_together(a, b), !alone(a) && !alone(b), "{a} and {b}");
                assert_eq!(can_open_together(a, b), can_open_together(b, a));
            }
        }
        assert!(can_open_together(Backend::Wasapi, Backend::Asio));
    }

    #[test]
    fn the_main_output_reads_the_first_input_of_its_card_as_its_own() {
        let main = (Backend::Wasapi, &device("out", "FLX4"));
        let (umc, flx, flx_too) = (device("a", "UMC"), device("b", "FLX4"), device("c", "FLX4"));
        let asio = device("d", "FLX4");
        let inputs = [
            (Backend::Wasapi, &umc),
            (Backend::Asio, &asio),
            (Backend::Wasapi, &flx),
            (Backend::Wasapi, &flx_too),
        ];
        assert_eq!(
            native_input(main, &inputs, by_name),
            Some(2),
            "not another card, not another backend, one only"
        );
        assert_eq!(native_input(main, &inputs[..2], by_name), None);
        assert_eq!(native_input(main, &[], by_name), None);
    }

    #[test]
    fn the_main_devices_rate_is_the_one_all_run_at_when_they_all_take_it() {
        assert_eq!(common_rate(&[converting(48_000), native(48_000), converting(44_100)]), Some(48_000));
        assert_eq!(common_rate(&[native(44_100), converting(44_100)]), Some(44_100));
    }

    #[test]
    fn a_device_that_cannot_change_rate_sets_it_for_those_that_can() {
        // the main output converts, the turntables' input runs at the one rate it has
        assert_eq!(common_rate(&[converting(44_100), native(48_000)]), Some(48_000));
        assert_eq!(common_rate(&[converting(48_000), converting(96_000), native(44_100)]), Some(44_100));
    }

    #[test]
    fn devices_with_no_rate_in_common_are_told_by_the_first_that_does_not_follow() {
        use DeviceKind::{Input, Output};
        let offers = [native(48_000), converting(48_000), native(44_100), native(96_000)];
        assert_eq!(common_rate(&offers), None);
        let kinds = [Output, Output, Input, Input];
        let names: Vec<String> = ["main", "second", "turntables", "mic"].map(String::from).into();
        assert!(matches!(
            mismatch(&offers, &kinds, &names),
            AudioError::SampleRateMismatch { input: 44_100, output: 48_000 }
        ));
        let offers = [native(48_000), native(44_100)];
        assert!(matches!(
            mismatch(&offers, &[Output, Output], &names),
            AudioError::OutputRateMismatch { rate: 44_100, main: 48_000, .. }
        ));
    }

    #[test]
    fn a_rate_is_found_in_the_ranges_for_the_same_channels_and_a_format_the_streams_carry() {
        let default = config(2, 44_100, SampleFormat::I32);
        let ranges = [
            range(4, 48_000, 48_000, SampleFormat::I32),
            range(2, 48_000, 48_000, SampleFormat::F64),
            range(2, 48_000, 96_000, SampleFormat::F32),
        ];
        let at = config_at(&default, &ranges, 48_000).expect("takes it in float");
        assert_eq!((at.channels(), at.sample_rate(), at.sample_format()), (2, 48_000, SampleFormat::F32));
        assert!(config_at(&default, &ranges, 192_000).is_none());
        // and as it is where it runs there already
        let same = config_at(&default, &[], 44_100).expect("its own");
        assert_eq!(same.sample_format(), SampleFormat::I32);
        // the format of the default is the one kept when the range has it
        let ranges =
            [range(2, 48_000, 48_000, SampleFormat::F32), range(2, 48_000, 48_000, SampleFormat::I32)];
        assert_eq!(config_at(&default, &ranges, 48_000).map(|c| c.sample_format()), Some(SampleFormat::I32));
    }

    #[test]
    fn the_channels_of_the_devices_follow_one_another() {
        let sides = sides(&[2, 4, 8]);
        assert_eq!(
            sides,
            [
                Side { offset: 0, channels: 2 },
                Side { offset: 2, channels: 4 },
                Side { offset: 6, channels: 8 }
            ]
        );
        assert!(super::sides(&[]).is_empty());
    }
}

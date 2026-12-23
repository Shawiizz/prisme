//! What a request for several devices asks, settled before any of them is opened: how it is
//! carried out, which devices can go together, the rate each runs at, and where the channels of
//! each fall among the others'.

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
/// What only the devices tell is left to `start_multi`: a device left to the default one, and whether
/// a Windows output and an input are one card, which are taken here for one (an output and an input
/// held alone pass, and fail there if they are of two cards). Rates that differ stop nothing. To
/// choose among the devices of a plan, add them one by one and keep those that pass.
pub fn check_settings(settings: &MultiSettings) -> Result<(), AudioError> {
    let same_card = |backend, output: &_, input: &_| told_same_card(backend, output, input).unwrap_or(true);
    route(settings, same_card, |_| true).map(drop)
}

/// How a request is carried out.
#[derive(Debug)]
pub(super) enum Route {
    /// By [`crate::start`]: one device, or one card whose two sides run at one rate.
    Stream(StreamSettings),
    /// A card held alone whose input does not take the rate of its output: a bridge between them.
    Held(StreamSettings),
    /// By the first output, the main device, and bridges to the others.
    Several,
}

/// How `settings` are carried out, or what stops them: `same_card` tells whether an output and an
/// input of a backend are sides of one card, and `one_rate` whether those of a card run at one.
pub(super) fn route(
    settings: &MultiSettings,
    same_card: impl Fn(Backend, &DeviceRef, &DeviceRef) -> bool,
    one_rate: impl Fn(&StreamSettings) -> bool,
) -> Result<Route, AudioError> {
    if settings.outputs.is_empty() {
        return Err(AudioError::NoOutputDevice);
    }
    if let Some(single) = single(settings, same_card) {
        // these are one driver for both directions, at one rate
        let one_driver = matches!(single.backend, Backend::Asio | Backend::Jack | Backend::Usb);
        if single.input_device.is_none() || one_driver || one_rate(&single) {
            return Ok(Route::Stream(single));
        }
        if single.backend == Backend::WasapiExclusive {
            return Ok(Route::Held(single));
        }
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

/// A device as it is to be opened: its backend, what it is, and what it offers.
pub(super) type Placed<'a> = (Backend, &'a DeviceRef, &'a Offer);

/// Which of `inputs` the main output reads as its own, if any, and the rate they run at: the first
/// that is a side of its card, which runs on its clock, and shares a rate with it (see
/// [`shared_rate`]). One ring brings an input in, so one is.
pub(super) fn native_input(
    main: Placed,
    inputs: &[Placed],
    same_card: impl Fn(Backend, &DeviceRef, &DeviceRef) -> bool,
) -> Option<(usize, u32)> {
    let (backend, output, played) = main;
    inputs.iter().enumerate().find_map(|(n, &(b, input, read))| {
        let own = b == backend && same_card(backend, output, input);
        own.then(|| shared_rate(played, read)).flatten().map(|rate| (n, rate))
    })
}

/// The lowest rate that carries all one hears: at less, as the microphone of a headset, the sound
/// played would lose its highs.
const FULL_BAND: u32 = 44_100;

/// The rate the two sides of a card run at for its input to be read as it is, with no bridge and
/// none of its delay: the one both are set to, else that of the input, if the output takes it and
/// loses nothing by it. A turntable comes in by the input: its timecode is read at the rate it has.
pub(super) fn shared_rate(output: &Offer, input: &Offer) -> Option<u32> {
    let rate = input.rate();
    (output.rate() == rate || rate >= FULL_BAND && output.takes(rate)).then_some(rate)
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
    /// The rate it runs at when nothing else is asked. Some ASIO drivers do not tell before they
    /// play: a standard one they take, then, and none (zero) if they take neither.
    pub(super) fn rate(&self) -> u32 {
        let told = self.configs.first().map(SupportedStreamConfig::sample_rate);
        let standard = |range: &SupportedStreamConfigRange| range.try_with_standard_sample_rate();
        told.filter(|&rate| rate > 0)
            .or_else(|| self.ranges.iter().filter_map(standard).map(|config| config.sample_rate()).max())
            .unwrap_or(0)
    }

    /// The configurations to try at `rate`, the preferred first.
    pub(super) fn at(&self, rate: u32) -> Vec<SupportedStreamConfig> {
        self.configs.iter().filter_map(|config| config_at(config, &self.ranges, rate)).collect()
    }

    fn takes(&self, rate: u32) -> bool {
        self.configs.iter().any(|config| config_at(config, &self.ranges, rate).is_some())
    }

    /// The rate it runs at beside a main device at `main`: that one if it takes it, else its own,
    /// which its bridge converts.
    pub(super) fn beside(&self, main: u32) -> u32 {
        if self.takes(main) {
            main
        } else {
            self.rate()
        }
    }
}

/// `config` at `rate`: as it is where it runs there already, else as the device takes it, with the
/// same channels, in a format the streams can carry.
pub(super) fn config_at(
    config: &SupportedStreamConfig,
    ranges: &[SupportedStreamConfigRange],
    rate: u32,
) -> Option<SupportedStreamConfig> {
    if rate == 0 {
        return None;
    }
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
        match route(settings, same_card, |_| true) {
            Ok(Route::Stream(_)) => "start",
            Ok(Route::Held(_)) => "held",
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
        let Ok(Route::Stream(single)) = route(&wanted, by_name, |_| true) else { panic!("not for start") };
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
            matches!(route(&twice, by_name, |_| true), Err(AudioError::DeviceTwice(name)) if name == "default device")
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
        let (output, at) = (device("out", "FLX4"), native(48_000));
        let main = (Backend::Wasapi, &output, &at);
        let (umc, flx, flx_too) = (device("a", "UMC"), device("b", "FLX4"), device("c", "FLX4"));
        let asio = device("d", "FLX4");
        let inputs = [
            (Backend::Wasapi, &umc, &at),
            (Backend::Asio, &asio, &at),
            (Backend::Wasapi, &flx, &at),
            (Backend::Wasapi, &flx_too, &at),
        ];
        assert_eq!(
            native_input(main, &inputs, by_name),
            Some((2, 48_000)),
            "not another card, not another backend, one only"
        );
        assert_eq!(native_input(main, &inputs[..2], by_name), None);
        assert_eq!(native_input(main, &[], by_name), None);
    }

    #[test]
    fn an_input_the_main_card_cannot_share_a_rate_with_is_not_read_as_its_own() {
        let (output, mic, line) =
            (device("out", "Headset"), device("mic", "Headset"), device("l", "Headset"));
        let (played, slow, full) = (converting(48_000), native(16_000), native(48_000));
        let main = (Backend::Wasapi, &output, &played);
        let inputs = [(Backend::Wasapi, &mic, &slow), (Backend::Wasapi, &line, &full)];
        assert_eq!(native_input(main, &inputs[..1], by_name), None);
        assert_eq!(native_input(main, &inputs, by_name), Some((1, 48_000)), "the next one is");
    }

    #[test]
    fn a_card_runs_at_the_rate_of_its_input_unless_it_is_too_slow_for_music() {
        // Windows sets the rate of a card's outputs and of its inputs apart
        assert_eq!(shared_rate(&converting(48_000), &native(48_000)), Some(48_000));
        assert_eq!(shared_rate(&converting(48_000), &native(44_100)), Some(44_100), "a turntable");
        assert_eq!(shared_rate(&converting(44_100), &native(96_000)), Some(96_000));
        assert_eq!(shared_rate(&converting(48_000), &native(16_000)), None, "a headset's microphone");
        assert_eq!(shared_rate(&converting(16_000), &native(16_000)), Some(16_000), "both of a headset");
        assert_eq!(shared_rate(&native(48_000), &native(44_100)), None, "an output that cannot follow");
    }

    /// One card of `backend`, its output and its input.
    fn card(backend: Backend) -> MultiSettings {
        settings(&[on(backend, "out", "Headset")], &[on(backend, "in", "Headset")])
    }

    #[test]
    fn a_card_whose_sides_run_at_two_rates_goes_through_a_bridge() {
        // a USB headset, 48 kHz out and its microphone at 16; or a card Windows set apart
        let routed = |backend, one_rate| route(&card(backend), |_, _, _| true, |_| one_rate);
        for backend in [Backend::Wasapi, Backend::Alsa, Backend::CoreAudio, Backend::AAudio] {
            assert!(matches!(routed(backend, true), Ok(Route::Stream(_))), "{backend}");
            assert!(matches!(routed(backend, false), Ok(Route::Several)), "{backend}");
        }
        assert!(matches!(routed(Backend::WasapiExclusive, true), Ok(Route::Stream(_))));
        assert!(matches!(routed(Backend::WasapiExclusive, false), Ok(Route::Held(_))));
    }

    #[test]
    fn a_driver_of_both_directions_and_an_output_alone_are_not_asked_for_their_rates() {
        let unasked = |settings: &MultiSettings| {
            route(settings, |_, _, _| true, |card| panic!("{} asked for its rates", card.backend))
        };
        for backend in [Backend::Asio, Backend::Jack, Backend::Usb] {
            assert!(matches!(unasked(&card(backend)), Ok(Route::Stream(_))), "{backend}");
        }
        for backend in Backend::ALL {
            let alone = settings(&[on(backend, "out", "Speakers")], &[]);
            assert!(matches!(unasked(&alone), Ok(Route::Stream(_))), "{backend}");
        }
    }

    #[test]
    fn a_device_beside_the_main_one_follows_its_rate_if_it_can_and_never_moves_it() {
        assert_eq!(converting(44_100).beside(48_000), 48_000);
        assert_eq!(native(48_000).beside(48_000), 48_000);
        assert_eq!(native(44_100).beside(48_000), 44_100);
        assert_eq!(native(16_000).beside(48_000), 16_000);
    }

    #[test]
    fn a_driver_that_does_not_tell_its_rate_before_it_plays_is_given_a_standard_one() {
        let untold = |ranges| Offer { configs: vec![config(2, 0, SampleFormat::I32)], ranges };
        let at = |rate| range(2, rate, rate, SampleFormat::I32);
        assert_eq!(untold(vec![at(44_100), at(48_000), at(96_000)]).rate(), 48_000);
        assert_eq!(untold(vec![at(32_000), at(44_100)]).rate(), 44_100);
        assert_eq!(untold(vec![at(44_100), at(48_000)]).beside(44_100), 44_100);
        // one that takes none of them is not opened at no rate at all
        let mute = untold(vec![at(8_000)]);
        assert_eq!(mute.rate(), 0);
        assert!(mute.at(mute.rate()).is_empty());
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

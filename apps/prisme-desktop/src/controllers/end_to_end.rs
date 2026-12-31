//! Controllers played from one end to the other with the interface asleep: a MIDI controller
//! and a HID one, each by its shipped profile, their messages taken where a real device's are
//! (`Controllers::receive`, and for HID the reader thread of a simulated device), the actions
//! performed on a bench whose engine is run by hand (in turn on their lanes, waited for), and
//! what the controllers are sent back, their lights and values, read where they would be
//! written.

use super::{ControllerSetup, Controllers, JogSteps, Link, Use, UI_ACTION_EVENT};
use crate::actions::bench::{track, Bench, TRACK_S};
use crate::actions::{Source, DONE_EVENT, FAILED_EVENT};
use crate::controller_hid::{self, simulated};
use crate::state::lock;
use prisme_actions::input::Input;
use prisme_actions::view::LoopEdge;
use prisme_control::hid::{self, HidInfo};
use prisme_control::StemPart;
use prisme_engine::{ChannelSet, OutputRouting, MAX_DECKS};
use prisme_rig::{Access, ControlPart, DeviceKey, Known, Sink, Source as From, Span};
use prisme_session::JsonFile;
use serde_json::json;
use std::collections::BTreeMap;
use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Controllers with `device` in use, as Prisme keeps them, each of its decks on the one of the same
/// place.
fn controllers(device: &str) -> Arc<Controllers> {
    using(Controllers::wired_straight, device)
}

fn using(new: impl Fn(JsonFile<ControllerSetup>) -> Controllers, device: &str) -> Arc<Controllers> {
    let controllers = new(JsonFile::in_memory(ControllerSetup::default()));
    controllers.save(|s| s.device(device).used = Use::Always);
    Arc::new(controllers)
}

/// What the interface was told since last asked: of a failure, its code; of another event, its
/// name (an action it would perform, say).
fn told(bench: &Bench) -> Vec<String> {
    let told = bench.told().into_iter();
    told.map(|(event, payload)| match payload["code"].as_str() {
        Some(code) if event == FAILED_EVENT => code.to_owned(),
        _ => event,
    })
    .collect()
}

fn playing(bench: &Bench) -> bool {
    bench.status(0).playing
}

fn position(bench: &Bench) -> f64 {
    bench.status(0).position_s
}

fn load_id(bench: &Bench) -> Option<u64> {
    lock(&bench.state.tracks)[0].as_ref().map(|t| t.load_id)
}

/// A MIDI controller on its port, played by its shipped profile.
struct Midi {
    port: &'static str,
    controllers: Arc<Controllers>,
    bench: Arc<Bench>,
}

/// A Hercules DJControl Jogvision's port.
const JOGVISION: &str = "DJControl Jogvision";
/// A Behringer CMD DV-1's port.
const DV1: &str = "CMD DV-1";

impl Midi {
    fn plugged(port: &'static str) -> Self {
        Self::plugged_into(controllers(port), port)
    }

    /// A controller plugged in with no cable.
    fn unwired(port: &'static str) -> Self {
        Self::plugged_into(using(Controllers::new, port), port)
    }

    fn plugged_into(controllers: Arc<Controllers>, port: &'static str) -> Self {
        let bench = Arc::new(Bench::new());
        let jog = JogSteps::new(controllers.jog_steps_per_turn(port));
        controllers.opened(&bench, port, port.into(), jog, Link::Sent(Vec::new()));
        controllers.show(&bench.state);
        Self { port, controllers, bench }
    }

    /// The controller sends `message`, as its port gives it; once it is performed, the engine
    /// runs a moment.
    fn send(&self, message: &[u8]) {
        self.send_at(message, 0.0);
    }

    /// The controller sends `message` at `at_s` on its clock.
    fn send_at(&self, message: &[u8], at_s: f64) {
        let event = prisme_control::parse(message).unwrap();
        let steps = self.controllers.jog_steps_per_turn(self.port);
        self.controllers.receive(&self.bench, self.port, steps, event, at_s);
        self.bench.actions.settle();
        self.bench.run(0.01);
    }

    /// The knob or fader of `control` (its two first bytes) and its low half, at `at`.
    fn stands(&self, control: [u8; 2], at: u8) {
        self.send(&[control[0], control[1], at]);
        self.send(&[control[0], control[1] + 32, at]);
    }

    /// A turn of the clock: the settings that wait go where the controls stand, those that can.
    fn catch_up(&self) {
        self.controllers.catch_up(&self.bench, &self.bench.view());
        self.bench.actions.settle();
        self.bench.run(0.01);
    }

    /// The key of `note` (channel 1) pressed and let go.
    fn press(&self, note: u8) {
        self.send(&[0x90, note, 0x7f]);
        self.send(&[0x80, note, 0]);
    }

    /// What the controller was sent since last asked, a tick of the lights and values done.
    fn sent(&self) -> Vec<Vec<u8>> {
        self.controllers.tick(&self.bench.view(), None, 0.0);
        let mut connections = lock(&self.controllers.connections);
        let connection = connections.iter_mut().find(|c| c.device == self.port).unwrap();
        match &mut connection.link {
            Link::Sent(sent) => std::mem::take(sent),
            _ => unreachable!("a controller of the tests"),
        }
    }

    /// The last value the controller was sent for the light or value of `control` (its two
    /// first bytes), if it was sent one since last asked.
    fn shown(&self, control: [u8; 2]) -> Option<u8> {
        self.sent().iter().rev().find(|m| m[..2] == control).map(|m| m[2])
    }
}

const PLAY: u8 = 50;
const CUE: u8 = 49;
const HOT_CUE_1: u8 = 16;
/// The light of the first hot cue's delete key, which shows it too.
const HOT_CUE_1_DELETE: u8 = 24;
const LOAD_A: u8 = 81;
const VOLUME: u8 = 1;
const SIZE: u8 = 68;
const POSITION: u8 = 97;

#[test]
fn a_midi_controller_plays_its_deck_and_lights_it_with_the_interface_asleep() {
    let jogvision = Midi::plugged(JOGVISION);
    let bench = &jogvision.bench;
    assert_eq!(told(bench), Vec::<String>::new());
    let first = jogvision.sent();
    assert_eq!(first[..4], [vec![176, 127, 0], vec![177, 127, 0], vec![144, 70, 127], vec![176, 127, 127]]);
    assert!(first.contains(&vec![0x90, PLAY, 0]), "play dark");

    // the track the library selects, loaded on deck A
    let track = track("midi");
    bench.select(&track.0);
    jogvision.press(LOAD_A);
    let loaded = load_id(bench).expect("loaded on deck A");
    assert_eq!(told(bench), [DONE_EVENT], "the library left, the track chosen");

    // CUE held on the cue point plays from it, PLAY pressed meanwhile keeps it playing
    jogvision.send(&[0x90, CUE, 0x7f]);
    assert!(playing(bench));
    jogvision.press(PLAY);
    jogvision.send(&[0x80, CUE, 0]);
    assert!(playing(bench), "as on a CDJ");
    assert_eq!(jogvision.shown([0x90, PLAY]), Some(127));

    // a hot cue set where the track plays, then jumped to
    bench.run(0.5);
    let set_at = position(bench);
    jogvision.press(HOT_CUE_1);
    let lit = jogvision.sent();
    assert!(lit.contains(&vec![0x90, HOT_CUE_1, 126]), "{lit:?}");
    assert!(lit.contains(&vec![0x90, HOT_CUE_1_DELETE, 126]), "the light of its delete key too");
    bench.run(0.5);
    // the place in the track, on a ring of 127 steps
    let place = |seconds: f64| (seconds / TRACK_S * 127.0).round() as u8;
    assert_eq!(jogvision.shown([0xb0, POSITION]), Some(place(position(bench))));
    jogvision.press(HOT_CUE_1);
    assert!((position(bench) - set_at).abs() < 0.05, "back on the hot cue: {}", position(bench));
    assert_eq!(jogvision.shown([0xb0, POSITION]), Some(place(set_at)));

    // the deck plays: a load on it waits for the DJ to say yes, or is refused if the DJ chose so
    jogvision.press(LOAD_A);
    assert_eq!(told(bench), ["confirmReplace"]);
    bench.state.update_preferences(|p| p.dj.protect_playing = true);
    jogvision.press(LOAD_A);
    assert_eq!(told(bench), ["deckPlays"]);
    assert_eq!(load_id(bench), Some(loaded), "the track playing stays");

    // CUE while it plays: back to the cue point, stopped
    jogvision.press(CUE);
    assert!(!playing(bench));
    assert!(position(bench) < 0.02);
    assert_eq!(jogvision.shown([0x90, PLAY]), Some(0));

    // the screen left the volume at 0.2: the fader takes it once it reaches it
    let volume = || lock(&bench.state.decks)[0].volume;
    jogvision.send(&[0xb0, VOLUME, 127]);
    bench.perform("deck1.volume", Input::Value(0.2), Source::Interface { confirmed: false }).unwrap();
    jogvision.send(&[0xb0, VOLUME, 30]);
    assert_eq!(volume(), 0.2, "not picked up");
    jogvision.send(&[0xb0, VOLUME, 24]);
    assert_eq!(volume(), 24.0 / 127.0, "picked up as it crossed the setting");

    // the size encoder, a step to the right: the size doubles
    jogvision.send(&[0xb0, SIZE, 1]);
    assert_eq!(lock(&bench.state.decks)[0].size_beats, 8.0);
    let mut told = told(bench);
    told.dedup();
    assert_eq!(told, [DONE_EVENT], "the volume moved, for the interface to show");
}

/// The DV-1's encoder over the vocals of deck A, its ring (both on CC 32 of channel 7), and the
/// key under it muting them (note 32).
const VOCALS: [u8; 2] = [0xb6, 32];
const VOCALS_KEY: [u8; 2] = [0x96, 32];

#[test]
fn a_stem_cannot_move_until_the_track_is_separated_its_ring_and_its_key_dark_meanwhile() {
    let dv1 = Midi::plugged(DV1);
    let bench = &dv1.bench;
    bench.load(0, 10.0, None);
    let vocals = || {
        bench
            .state
            .with_track(0, |t| (t.stem_mix.level(StemPart::Vocals), t.stem_mix.playing(StemPart::Vocals)))
            .unwrap()
    };
    let sent = dv1.sent();
    let last =
        |sent: &[Vec<u8>], control: [u8; 2]| sent.iter().rev().find(|m| m[..2] == control).map(|m| m[2]);
    assert_eq!(last(&sent, VOCALS), Some(0), "the ring dark");
    assert_eq!(last(&sent, VOCALS_KEY), Some(0), "the key orange");

    // two steps to the left, the key pressed: nothing moves, nothing is said
    dv1.send(&[VOCALS[0], VOCALS[1], 63]);
    dv1.send(&[VOCALS[0], VOCALS[1], 63]);
    dv1.send(&[VOCALS_KEY[0], VOCALS_KEY[1], 0x7f]);
    dv1.send(&[0x86, VOCALS_KEY[1], 0]);
    assert_eq!(vocals(), (1.0, true));
    assert_eq!(told(bench), Vec::<String>::new(), "not even that it moved");
    assert_eq!(dv1.sent(), Vec::<Vec<u8>>::new(), "dark still");

    // separated: the ring shows the level, the key lights, both drive them
    crate::actions::deck::separated(bench, 0, &[prisme_engine::Stem::Vocals]);
    let sent = dv1.sent();
    assert_eq!(last(&sent, VOCALS), Some(15), "at full level");
    assert_eq!(last(&sent, VOCALS_KEY), Some(1), "blue: it plays");
    dv1.send(&[VOCALS[0], VOCALS[1], 63]);
    assert!((vocals().0 - 0.96).abs() < 1e-6, "{:?}", vocals());
    assert_eq!(dv1.shown(VOCALS), Some(14));
}

/// The DV-1's keys of deck A at first (channel 7): STORE loads on it, ERASE is a shift that
/// closes what is open let go alone, and under it the first hot cue's pad deletes it.
const STORE: u8 = 86;
const ERASE: u8 = 85;
const DV1_PLAY: u8 = 36;
const DV1_HOT_CUE_1: u8 = 92;

impl Midi {
    /// The key of `note` on channel 7 pressed, or let go.
    fn key(&self, note: u8, down: bool) {
        self.send(&[if down { 0x96 } else { 0x86 }, note, if down { 0x7f } else { 0 }]);
    }

    fn press_on_7(&self, note: u8) {
        self.key(note, true);
        self.key(note, false);
    }
}

#[test]
fn a_question_is_asked_again_by_its_key_and_closed_by_a_shift_let_go_alone() {
    let dv1 = Midi::plugged(DV1);
    let bench = &dv1.bench;
    let track = track("dv1");
    bench.select(&track.0);
    dv1.press_on_7(STORE);
    let loaded = load_id(bench).expect("loaded on deck A");
    dv1.press_on_7(DV1_PLAY);
    assert!(playing(bench));
    bench.told();

    // STORE on the deck that plays asks; pressed again, it asks the same, which the interface
    // takes for yes
    dv1.press_on_7(STORE);
    dv1.press_on_7(STORE);
    let asked = bench.told();
    assert_eq!(asked.len(), 2, "{asked:?}");
    assert_eq!(asked[0], asked[1]);
    let (event, question) = &asked[0];
    assert_eq!(event, FAILED_EVENT);
    assert_eq!(question["code"], "confirmReplace");
    assert_eq!(question["target"], "library.load1");
    assert_eq!(load_id(bench), Some(loaded), "nothing loaded until the DJ says yes");

    // ERASE let go alone: what is open closes, the question answered no
    dv1.press_on_7(ERASE);
    let close =
        |value: f32| (UI_ACTION_EVENT.to_owned(), json!({ "target": "general.close", "value": value }));
    assert_eq!(bench.told(), [close(1.0), close(0.0)]);

    // ERASE held over a pad: the hot cue deleted, nothing closed; PLAY between plays on
    dv1.press_on_7(DV1_HOT_CUE_1);
    let cues = || bench.state.with_track(0, |t| t.cues.len()).unwrap();
    assert_eq!(cues(), 1, "set");
    dv1.key(ERASE, true);
    dv1.press_on_7(DV1_HOT_CUE_1);
    dv1.key(ERASE, false);
    assert_eq!(cues(), 0, "deleted");
    assert_eq!(told(bench), Vec::<String>::new());
    dv1.key(ERASE, true);
    dv1.key(ERASE, false);
    assert_eq!(bench.told(), [close(1.0), close(0.0)], "alone again");
    assert!(playing(bench));
}

/// A Traktor Kontrol S4 MK2, simulated: its reports read by the thread a real one is read by.
struct S4 {
    id: u32,
    controllers: Arc<Controllers>,
    bench: Arc<Bench>,
    /// A report read and done with, for each.
    read: Receiver<()>,
    /// The last output report of each id written to it.
    written: BTreeMap<u8, Vec<u8>>,
    /// The two input reports as last fed: keys, then faders and encoders.
    keys: Vec<u8>,
    faders: Vec<u8>,
}

impl S4 {
    const VENDOR: u16 = 0x17cc;
    const PRODUCT: u16 = 0x1310;

    fn plugged() -> Self {
        let info = HidInfo {
            vendor_id: Self::VENDOR,
            product_id: Self::PRODUCT,
            interface: Some(4),
            usage_page: 0xff01,
            usage: 1,
        };
        let id = simulated::plug("Traktor Kontrol S4 MK2", info, true, BTreeMap::from([(1, 21), (2, 79)]));
        let plugged = simulated::plugged(id).unwrap();
        let device = plugged.name.clone();
        assert_eq!(device, hid::device_name("Traktor Kontrol S4 MK2", Self::VENDOR, Self::PRODUCT));
        let controllers = controllers(&device);
        let bench = Arc::new(Bench::new());
        let profile = controllers.profile(&device).unwrap();
        let (done, read) = mpsc::channel();
        let jog = JogSteps::new(controllers.jog_steps_per_turn(&device));
        let (receiving, on, name, steps) = (controllers.clone(), bench.clone(), device.clone(), jog.clone());
        let link =
            controller_hid::Link::open(&plugged, profile.hid.as_ref(), Some(true), move |read, at_s| {
                receiving.receive_hid(&on, &name, &read, steps.get(), at_s);
                let _ = done.send(());
            })
            .unwrap();
        controllers.opened(&bench, &device, device.clone(), jog, Link::Hid(link));
        let mut s4 = Self {
            id,
            controllers,
            bench,
            read,
            written: BTreeMap::new(),
            keys: vec![0; 21],
            faders: vec![0; 79],
        };
        s4.keys[0] = 1;
        s4.faders[0] = 2;
        // the tempo fader in its middle
        s4.faders[S4_TEMPO + 1] = 0x08;
        s4.feed(s4.keys.clone());
        s4.feed(s4.faders.clone());
        s4
    }

    /// The device sends `report`; once read and performed, the engine runs a moment.
    fn feed(&self, report: Vec<u8>) {
        simulated::feed(self.id, report).unwrap();
        self.read.recv_timeout(Duration::from_secs(5)).expect("the report read");
        self.bench.actions.settle();
        self.bench.run(0.01);
    }

    /// The keys report with bit `mask` of `byte` down or up.
    fn key(&mut self, byte: usize, mask: u8, down: bool) {
        if down {
            self.keys[byte] |= mask;
        } else {
            self.keys[byte] &= !mask;
        }
        self.feed(self.keys.clone());
    }

    fn press(&mut self, byte: usize, mask: u8) {
        self.key(byte, mask, true);
        self.key(byte, mask, false);
    }

    /// The faders report with the 12 bits from `byte` at `value`.
    fn fader(&mut self, byte: usize, value: u16) {
        self.faders[byte] = value as u8;
        self.faders[byte + 1] = (self.faders[byte + 1] & 0xf0) | (value >> 8) as u8;
        self.feed(self.faders.clone());
    }

    /// Whether the bytes from `byte` of output report `report` come to be `expected` as the
    /// device is written what the lights show now (its thread writes them within a few
    /// milliseconds), a second at most; else what they were.
    fn shows(&mut self, report: u8, byte: usize, expected: &[u8]) -> Result<(), Option<Vec<u8>>> {
        self.controllers.tick(&self.bench.view(), None, 0.0);
        let until = Instant::now() + Duration::from_secs(1);
        loop {
            for written in simulated::written(self.id) {
                self.written.insert(written[0], written);
            }
            let shown = self.written.get(&report).map(|w| &w[byte..byte + expected.len()]);
            if shown == Some(expected) {
                return Ok(());
            }
            if Instant::now() >= until {
                return Err(shown.map(<[u8]>::to_vec));
            }
            std::thread::sleep(Duration::from_millis(2));
        }
    }
}

impl Drop for S4 {
    fn drop(&mut self) {
        lock(&self.controllers.connections).clear();
        simulated::unplug(self.id);
    }
}

/// Where the S4's keys of the left deck are, by report byte and bit.
const KEYS: usize = 0x0d;
const S4_PLAY: u8 = 0x01;
const S4_CUE: u8 = 0x02;
const S4_SHIFT: u8 = 0x08;
const S4_HOT_CUE_1: u8 = 0x80;
const BROWSE_KEYS: usize = 0x0f;
const S4_LOAD_A: u8 = 0x10;
const S4_LAYER_C: u8 = 0x20;
/// The left deck's tempo and volume faders, 12 bits.
const S4_TEMPO: usize = 9;
const S4_VOLUME: usize = 55;
/// Its encoder, a nibble counting turns: under shift, the tempo a step a turn.
const S4_ENCODER: usize = 1;
/// The output report of the deck's lights, and the bytes of the play key's and the first hot
/// cue's (red, green, blue).
const LIGHTS: u8 = 0x81;
const PLAY_LED: usize = 0x20;
const HOT_CUE_1_LED: usize = 0x01;

#[test]
fn a_hid_controller_plays_its_deck_from_its_reader_thread_and_lights_it_in_its_reports() {
    let mut s4 = S4::plugged();
    let bench = s4.bench.clone();
    assert_eq!(s4.shows(LIGHTS, PLAY_LED, &[9]), Ok(()), "play dim");

    let track = track("hid");
    bench.select(&track.0);
    s4.press(BROWSE_KEYS, S4_LOAD_A);
    let loaded = load_id(&bench).expect("loaded on deck A");
    assert_eq!(told(&bench), [DONE_EVENT], "the library left, the track chosen");

    s4.press(KEYS, S4_PLAY);
    assert!(playing(&bench));
    assert_eq!(s4.shows(LIGHTS, PLAY_LED, &[127]), Ok(()), "play lit");

    // a hot cue set, then jumped to; its pad lit in the hot cue's colour
    bench.run(0.5);
    let set_at = position(&bench);
    assert_eq!(s4.shows(LIGHTS, HOT_CUE_1_LED, &[8, 1, 1]), Ok(()), "an empty pad dim");
    s4.press(KEYS, S4_HOT_CUE_1);
    assert_eq!(s4.shows(LIGHTS, HOT_CUE_1_LED, &[127, 41, 32]), Ok(()), "a set pad lit in its colour");
    bench.run(0.5);
    s4.press(KEYS, S4_HOT_CUE_1);
    assert!((position(&bench) - set_at).abs() < 0.05, "back on the hot cue: {}", position(&bench));

    // a load on the deck that plays waits for the DJ to say yes
    s4.press(BROWSE_KEYS, S4_LOAD_A);
    assert_eq!(told(&bench), ["confirmReplace"]);
    assert_eq!(load_id(&bench), Some(loaded));

    s4.press(KEYS, S4_CUE);
    assert!(!playing(&bench));
    assert_eq!(s4.shows(LIGHTS, PLAY_LED, &[9]), Ok(()), "play dim again");

    // the volume fader, at its bottom, far from the setting the screen gave: it takes it once it
    // crosses it
    let volume = || lock(&bench.state.decks)[0].volume;
    s4.fader(S4_VOLUME, 1200);
    bench.perform("deck1.volume", Input::Value(0.5), Source::Interface { confirmed: false }).unwrap();
    s4.fader(S4_VOLUME, 1900);
    assert_eq!(volume(), 0.5, "not picked up");
    s4.fader(S4_VOLUME, 2300);
    assert_eq!(volume(), 2300.0 / 4095.0, "picked up");

    // shift held, the encoder a turn to the right: the key up a semitone
    s4.key(KEYS, S4_SHIFT, true);
    s4.faders[S4_ENCODER] = 0x10;
    s4.feed(s4.faders.clone());
    s4.key(KEYS, S4_SHIFT, false);
    assert_eq!(bench.state.with_track(0, |t| t.key_shift).ok(), Some(1));
    let mut told = told(&bench);
    told.dedup();
    assert_eq!(told, [DONE_EVENT], "the volume and the key moved, for the interface to show");
}

/// A Pioneer DDJ-SB2's port, and where its keys are: the left deck's on channel 1, the right one's
/// on channel 2, the left pads on channel 8, the first unit of effects on channel 5.
const SB2: &str = "DDJ-SB2";
const SB2_SYNC: u8 = 0x58;
const SB2_FX_1: [u8; 2] = [0x94, 71];
const SB2_FX_1_SHIFTED: [u8; 2] = [0x94, 99];
const SB2_LOOP_IN: [u8; 2] = [0x97, 32];
const SB2_LOOP_OUT: [u8; 2] = [0x97, 33];
const SB2_LOOP_OUT_SHIFTED: [u8; 2] = [0x97, 41];
const SB2_JOG_TOUCH: [u8; 2] = [0x90, 0x36];
/// Its jog wheel turned by its top, by its top under shift, then by its ring, as it does let go.
const SB2_JOG_TOP: [u8; 2] = [0xb0, 0x22];
const SB2_JOG_TOP_SHIFTED: [u8; 2] = [0xb0, 0x1f];
const SB2_JOG_RING: [u8; 2] = [0xb0, 0x21];
const SB2_JOG_STEPS: f64 = 720.0;

impl Midi {
    /// The key `[status, note]` pressed, then let go.
    fn tap(&self, [status, note]: [u8; 2]) {
        self.send(&[status, note, 0x7f]);
        self.send(&[status, note, 0]);
    }

    /// The tempo fader of the deck on `channel` brought from `from` to `to`, step by step.
    fn tempo_fader(&self, channel: u8, from: u8, to: u8) {
        let steps: Vec<u8> = if from < to { (from..=to).collect() } else { (to..=from).rev().collect() };
        for value in steps {
            self.send(&[0xb0 | channel, 0, value]);
            self.send(&[0xb0 | channel, 32, 0]);
        }
        self.bench.run(0.1);
    }

    /// The wheel at `control` turned by `speed` turns a second for `seconds` from `from_s`.
    fn wheel(&self, [status, controller]: [u8; 2], speed: f64, from_s: f64, seconds: f64) {
        let messages = (seconds * 100.0).round() as usize;
        let steps = (speed * SB2_JOG_STEPS / 100.0).round() as i8;
        for n in 1..=messages {
            let value = (64 + i16::from(steps)) as u8;
            self.send_at(&[status, controller, value], from_s + n as f64 / 100.0);
        }
    }
}

/// An SB2 with a track at 128 BPM on deck A and one at 120 on deck B, both playing.
fn mixing_sb2() -> Midi {
    let sb2 = Midi::plugged(SB2);
    sb2.bench.load(0, 60.0, Some(128.0));
    sb2.bench.load(1, 60.0, Some(120.0));
    sb2.tap([0x90, 0x0b]);
    sb2.tap([0x91, 0x0b]);
    sb2.bench.run(0.5);
    sb2
}

/// The tempos the decks A and B play at, in BPM.
fn tempos(bench: &Bench) -> [f64; 2] {
    [bench.status(0).speed * 128.0, bench.status(1).speed * 120.0]
}

#[test]
fn sync_pressed_locks_the_deck_and_either_tempo_fader_then_moves_both() {
    let sb2 = mixing_sb2();
    let bench = &sb2.bench;
    sb2.tap([0x91, SB2_SYNC]);
    bench.run(2.0);
    assert_eq!(sb2.shown([0x91, SB2_SYNC]), Some(127), "lit");
    let near = |[a, b]: [f64; 2], bpm: f64| (a - bpm).abs() < 0.3 && (b - bpm).abs() < 0.3;
    assert!(near(tempos(bench), 128.0), "{:?}", tempos(bench));

    // the leader's fader, from its middle
    sb2.tempo_fader(0, 64, 96);
    bench.run(1.0);
    let led = tempos(bench);
    assert!((led[0] / 128.0 - 1.0).abs() > 0.03, "moved: {led:?}");
    assert!(near(led, led[0]), "{led:?}");

    // the fader of the deck that follows, far from the tempo they play at: it moves both at once
    sb2.tempo_fader(1, 40, 52);
    bench.run(1.0);
    let followed = tempos(bench);
    let moved = (led[0] - followed[0]).abs();
    assert!((moved / 120.0 - 0.16 * 12.0 / 128.0).abs() < 0.002, "{led:?} then {followed:?}");
    assert!(near(followed, followed[0]), "{followed:?}");

    // the leader's again, no more where the tempo is: from where it stands too
    sb2.tempo_fader(0, 96, 84);
    bench.run(1.0);
    let back = tempos(bench);
    assert!((back[0] - led[0]).abs() < 0.3, "{led:?} then {back:?}");
    assert!(near(back, back[0]), "{back:?}");
    assert!(bench.status(1).sync.locked);

    sb2.tap([0x91, SB2_SYNC]);
    assert!(!bench.status(1).sync.locked);
    assert_eq!(sb2.shown([0x91, SB2_SYNC]), Some(0));
}

#[test]
fn an_effect_key_turns_its_effect_on_as_it_is_pressed_and_under_shift_changes_it() {
    let sb2 = mixing_sb2();
    let slot = || lock(&sb2.bench.state.decks)[0].fx.slots[0];
    let kind = slot().kind;
    sb2.sent();
    sb2.send(&[SB2_FX_1[0], SB2_FX_1[1], 0x7f]);
    assert!(slot().enabled, "on the beat, not once let go");
    assert_eq!(sb2.shown(SB2_FX_1), Some(127));
    sb2.send(&[SB2_FX_1[0], SB2_FX_1[1], 0]);
    sb2.tap(SB2_FX_1_SHIFTED);
    assert_ne!(slot().kind, kind);
    assert!(slot().enabled);
    sb2.tap(SB2_FX_1);
    assert!(!slot().enabled);
}

#[test]
fn out_pressed_while_a_loop_plays_gives_its_end_to_the_jog_wheel_until_pressed_again() {
    let sb2 = mixing_sb2();
    let bench = &sb2.bench;
    sb2.tap(SB2_LOOP_IN);
    bench.run(2.0);
    sb2.tap(SB2_LOOP_OUT);
    let region = || bench.status(0).looping.region.unwrap();
    let set = region();
    assert_eq!(sb2.shown(SB2_LOOP_OUT), Some(127), "the loop plays");
    sb2.tap(SB2_LOOP_OUT);
    assert_eq!(sb2.shown(SB2_LOOP_IN), Some(0), "OUT alone lit");

    // a quarter turn by the top: the end alone moves, a tenth of a second, the track playing on
    sb2.send(&[SB2_JOG_TOUCH[0], SB2_JOG_TOUCH[1], 0x7f]);
    sb2.wheel(SB2_JOG_TOP, 2.5, 0.0, 0.1);
    assert!((region().end_s - (set.end_s + 0.1)).abs() < 1e-6, "{set:?} then {:?}", region());
    assert_eq!(region().start_s, set.start_s);
    assert!((bench.status(0).speed - 1.0).abs() < 0.01, "{}", bench.status(0).speed);
    sb2.send(&[SB2_JOG_TOUCH[0], SB2_JOG_TOUCH[1], 0]);

    let moved = region();
    sb2.tap(SB2_LOOP_OUT);
    assert_eq!(region(), moved, "confirmed, not set again where the track plays");
    sb2.wheel(SB2_JOG_RING, 2.5, 1.0, 0.1);
    assert_eq!(region(), moved, "the wheel is the track's again");
}

#[test]
fn under_shift_out_moves_the_loop_by_its_length_and_the_jog_wheel_searches() {
    let sb2 = mixing_sb2();
    let bench = &sb2.bench;
    sb2.tap(SB2_LOOP_IN);
    bench.run(2.0);
    sb2.tap(SB2_LOOP_OUT);
    let region = || bench.status(0).looping.region.unwrap();
    let set = region();
    sb2.tap(SB2_LOOP_OUT_SHIFTED);
    assert!((region().start_s - set.end_s).abs() < 1e-6, "{set:?} then {:?}", region());
    assert!((region().length_s() - set.length_s()).abs() < 1e-6);
    assert!(region().contains(position(bench)), "played at once");

    bench.state.send_if_running(prisme_engine::Command::ExitLoop { deck: 0 }).unwrap();
    bench.run(0.01);
    let before = position(bench);
    sb2.wheel(SB2_JOG_TOP_SHIFTED, 2.5, 0.0, 0.4);
    let gone = position(bench) - before;
    assert!((9.0..12.0).contains(&gone), "a turn goes through ten seconds: {gone}");
}

#[test]
fn a_jog_wheel_spun_back_and_let_go_takes_the_track_with_it_until_it_slows() {
    let sb2 = mixing_sb2();
    let bench = &sb2.bench;
    bench.run(20.0);
    let before = position(bench);
    sb2.send_at(&[SB2_JOG_TOUCH[0], SB2_JOG_TOUCH[1], 0x7f], 0.0);
    sb2.wheel(SB2_JOG_TOP, -3.0, 0.0, 0.1);
    sb2.send_at(&[SB2_JOG_TOUCH[0], SB2_JOG_TOUCH[1], 0], 0.105);
    sb2.wheel(SB2_JOG_RING, -3.0, 0.105, 0.5);
    let spun = before - position(bench);
    let turns = 0.6 * 3.0;
    assert!((spun - turns * prisme_engine::JOG_TURN_S).abs() < 0.2, "{spun} s back");
    sb2.wheel(SB2_JOG_RING, -0.3, 0.605, 0.2);
    bench.run(0.5);
    assert!((bench.status(0).speed - 1.0).abs() < 0.02, "it plays on: {}", bench.status(0).speed);
}

/// A Pioneer DDJ-FLX4's port and keys: its left deck on channel 1, Beat FX on channels 5 and 6.
const FLX4: &str = "DDJ-FLX4";
const FLX4_PAD_FX_1: [u8; 2] = [0x90, 30];
/// The first of eight pads in each mode of the effects: the left deck's, then under SHIFT, and the
/// right deck's.
const FLX4_PADS_FX_1: [u8; 2] = [0x97, 16];
const FLX4_PADS_FX_1_SHIFTED: [u8; 2] = [0x98, 16];
const FLX4_PADS_FX_2: [u8; 2] = [0x97, 80];
const FLX4_PADS_FX_1_B: [u8; 2] = [0x99, 16];
const FLX4_CHANNEL_1: [u8; 2] = [0x94, 16];
const FLX4_CHANNEL_2: [u8; 2] = [0x95, 17];
const FLX4_BEAT_FX: [u8; 2] = [0x94, 71];
const FLX4_BEAT_RIGHT: [u8; 2] = [0x94, 75];
const FLX4_PLAY: [u8; 2] = [0x90, 11];
const FLX4_PLAY_B: [u8; 2] = [0x91, 11];
const FLX4_LOOP_IN: [u8; 2] = [0x90, 16];
const FLX4_4_BEAT_EXIT: [u8; 2] = [0x90, 77];
/// What BEAT SYNC sends held for a second, in place of its own message.
const FLX4_SYNC_HELD_B: [u8; 2] = [0x91, 92];

#[test]
fn a_pad_mode_key_is_answered_so_that_the_controller_changes_its_pads() {
    let flx4 = Midi::plugged(FLX4);
    flx4.sent();
    flx4.send(&[FLX4_PAD_FX_1[0], FLX4_PAD_FX_1[1], 0x7f]);
    assert_eq!(flx4.shown(FLX4_PAD_FX_1), Some(0x7f));
    assert_eq!(told(&flx4.bench), ["ui-action"], "the pads on the screen change too");
}

#[test]
fn each_pad_of_effects_plays_its_own_while_held_and_is_lit() {
    let flx4 = Midi::plugged(FLX4);
    let bench = &flx4.bench;
    bench.load(0, 60.0, Some(120.0));
    flx4.tap(FLX4_PLAY);
    bench.run(1.0);
    let hold = |[status, first]: [u8; 2], pad: u8, held: bool| {
        flx4.send(&[status, first + pad, if held { 0x7f } else { 0 }]);
        bench.run(0.05);
    };
    let held = || bench.status(0).pad_fx;
    for (pads, first) in [(FLX4_PADS_FX_1, 0), (FLX4_PADS_FX_1_SHIFTED, 8)] {
        for pad in 0..8 {
            let key = [pads[0], pads[1] + pad];
            hold(pads, pad, true);
            assert_eq!(held(), 1 << (first + pad));
            assert_eq!(flx4.shown(key), Some(0x7f), "{key:?}");
            hold(pads, pad, false);
            assert_eq!((held(), flx4.shown(key)), (0, Some(0)), "{key:?}");
        }
    }

    // PAD FX 2 starts with slip loops, each taking the place of the one held
    let looping = || bench.status(0).looping;
    let slip_loop = |pad: u8, on: bool| hold(FLX4_PADS_FX_2, pad, on);
    slip_loop(3, true);
    assert_eq!((looping().rolling, looping().beats), (true, Some(0.5)));
    slip_loop(0, true);
    assert_eq!(looping().beats, Some(0.0625));
    assert_eq!(flx4.shown(FLX4_PADS_FX_2), Some(0x7f));
    slip_loop(0, false);
    assert_eq!(looping().beats, Some(0.5));
    slip_loop(3, false);
    assert!(!looping().active);
}

const FLX4_TRIM: [u8; 2] = [0xb0, 4];
const FLX4_VOLUME: [u8; 2] = [0xb0, 19];
const FLX4_LOW: [u8; 2] = [0xb0, 15];
const FLX4_TEMPO: [u8; 2] = [0xb0, 0];
const FLX4_CROSSFADER: [u8; 2] = [0xb6, 31];
/// Its switch choosing the channels of the BEAT FX, on the first.
const FLX4_CH_SELECT_1: [u8; 2] = [0x94, 16];

#[test]
fn the_settings_go_where_the_knobs_of_a_controller_plugged_in_stand() {
    let flx4 = Midi::plugged(FLX4);
    let bench = &flx4.bench;
    let trim = || lock(&bench.state.decks)[0].strip.trim;
    let stands = |at: u8| flx4.stands(FLX4_TRIM, at);
    let middle = trim();
    stands(0);
    let lowest = trim();
    assert!(lowest < middle);
    assert_eq!(told(bench), Vec::<String>::new(), "no knob was turned");

    // unplugged while it plays, its knob turned, plugged in again
    bench.load(0, 60.0, None);
    flx4.tap(FLX4_PLAY);
    bench.run(0.1);
    told(bench);
    let again = || {
        flx4.controllers.close(FLX4);
        let jog = JogSteps::new(flx4.controllers.jog_steps_per_turn(FLX4));
        flx4.controllers.opened(bench, FLX4, FLX4.into(), jog, Link::Sent(Vec::new()));
    };
    again();
    stands(127);
    flx4.catch_up();
    assert_eq!(trim(), lowest, "the jump would be heard");
    flx4.tap(FLX4_PLAY);
    bench.run(0.5);
    flx4.catch_up();
    assert!(trim() > middle, "it stopped");
    assert_eq!(told(bench), Vec::<String>::new());
}

/// What a DDJ-FLX4 answered when it was asked where its controls stand: both TRIM and both faders at
/// their lowest, the crossfader to the left, the rest in the middle.
const FLX4_ANSWER: [[u8; 3]; 40] = [
    [0xb0, 4, 0],
    [0xb0, 36, 0],
    [0xb1, 4, 0],
    [0xb1, 36, 0],
    [0xb0, 7, 64],
    [0xb0, 39, 0],
    [0xb1, 7, 64],
    [0xb1, 39, 0],
    [0xb0, 11, 64],
    [0xb0, 43, 0],
    [0xb1, 11, 64],
    [0xb1, 43, 0],
    [0xb0, 15, 64],
    [0xb0, 47, 0],
    [0xb1, 15, 64],
    [0xb1, 47, 0],
    [0xb0, 19, 0],
    [0xb0, 51, 0],
    [0xb1, 19, 0],
    [0xb1, 51, 0],
    [0xb0, 0, 64],
    [0xb0, 32, 0],
    [0xb1, 0, 64],
    [0xb1, 32, 0],
    [0xb6, 23, 64],
    [0xb6, 55, 0],
    [0xb6, 24, 64],
    [0xb6, 56, 0],
    [0xb6, 31, 0],
    [0xb6, 63, 0],
    [0xb4, 2, 64],
    [0xb4, 34, 0],
    [0xb5, 2, 64],
    [0xb5, 34, 0],
    [0x90, 23, 127],
    [0x91, 23, 127],
    [0x94, 17, 0],
    [0x95, 16, 0],
    [0x95, 17, 0],
    [0x94, 16, 127],
];

#[test]
fn a_flx4_asked_where_its_controls_stand_takes_every_setting_there() {
    let flx4 = Midi::plugged(FLX4);
    let bench = &flx4.bench;
    let middle = standing(bench).trim;
    let answer = || FLX4_ANSWER.iter().for_each(|message| flx4.send(message));
    answer();
    flx4.catch_up();
    let decks = || *lock(&bench.state.decks);
    for deck in &decks()[..2] {
        assert_eq!((deck.strip.trim, deck.volume), (0.0, 0.0));
        assert!(deck.strip.eq.iter().all(|gain| (gain - 1.0).abs() < 0.02), "{:?}", deck.strip.eq);
    }
    assert_eq!(*lock(&bench.state.crossfader), -1.0);
    let unit = *lock(&bench.state.unit);
    assert_eq!((&unit.decks[..2], unit.master), (&[true, false][..], false), "CH SELECT on 1");
    assert!(bench.view().decks[..2].iter().all(|deck| (deck.pitch - 1.0).abs() < 1e-3));
    assert_eq!(told(bench), Vec::<String>::new(), "no knob was turned");

    // asked again: what was changed on the screen since is left as it is
    lock(&bench.state.decks)[0].strip.trim = middle;
    answer();
    flx4.catch_up();
    assert_eq!((decks()[0].strip.trim, decks()[1].strip.trim), (middle, 0.0));
    assert_eq!(told(bench), Vec::<String>::new(), "no knob was turned since either");
    flx4.stands(FLX4_LOW, 20);
    assert_eq!(told(bench), ["action-done"], "this one was");
    let low = decks()[0].strip.eq[0];
    flx4.send(&[FLX4_LOW[0], FLX4_LOW[1] + 32, 90]);
    assert!(decks()[0].strip.eq[0] > low, "by its fine half alone");
}

/// Everything a FLX4 lays on a deck and the mixer, as [`standing`] reads it.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Standing {
    trim: f32,
    volume: f32,
    low: f32,
    tempo: f64,
    crossfader: f32,
    unit_on_a: bool,
}

fn standing(bench: &Bench) -> Standing {
    let view = bench.view();
    let deck = lock(&bench.state.decks)[0];
    Standing {
        trim: deck.strip.trim,
        volume: deck.volume,
        low: deck.strip.eq[0],
        tempo: view.decks[0].pitch,
        crossfader: *lock(&bench.state.crossfader),
        unit_on_a: lock(&bench.state.unit).decks[0],
    }
}

/// A FLX4 tells once where all its controls stand: those of its left side at their lowest, its
/// crossfader to the left, CH SELECT on its first channel.
fn tell_all(flx4: &Midi) {
    for control in [FLX4_TRIM, FLX4_VOLUME, FLX4_LOW, FLX4_TEMPO, FLX4_CROSSFADER] {
        flx4.stands(control, 0);
    }
    flx4.send(&[FLX4_CH_SELECT_1[0], FLX4_CH_SELECT_1[1], 0x7f]);
}

/// The cables Prisme lays by itself as it meets a FLX4.
fn cable_all(flx4: &Midi) {
    let (bench, own) = (&flx4.bench, |part| From::Control { controller: DeviceKey::new("ddj-flx4"), part });
    bench.state.edit_rig(|rig| {
        for deck in [0, 1] {
            rig.connect(own(ControlPart::Deck { deck }), Sink::Deck { deck }, 2).unwrap();
        }
        rig.connect(own(ControlPart::Mixer), Sink::Mixer, 2).unwrap();
    });
    flx4.controllers.follow_cables(bench, &bench.state);
}

#[test]
fn what_a_controller_told_before_it_was_cabled_and_before_prisme_mixed_is_not_lost() {
    let flx4 = Midi::unwired(FLX4);
    let bench = &flx4.bench;
    let mixing = bench.state.routing();
    bench.route(OutputRouting::external([None; MAX_DECKS], ChannelSet::NONE));
    let before = standing(bench);
    tell_all(&flx4);
    flx4.catch_up();
    assert_eq!(standing(bench), before, "it drives nothing yet");

    cable_all(&flx4);
    flx4.catch_up();
    let cabled = standing(bench);
    assert_eq!((cabled.trim, cabled.volume, cabled.low), (before.trim, before.volume, before.low));
    assert!(cabled.tempo != before.tempo, "the tempo is no matter of the mixer's");

    bench.route(mixing);
    flx4.catch_up();
    let there = standing(bench);
    assert!(there.trim < before.trim && there.low < before.low, "{there:?}");
    assert_eq!((there.volume, there.crossfader, there.unit_on_a), (0.0, -1.0, true));
    assert_eq!(told(bench), Vec::<String>::new(), "no knob was turned");

    // a setting changed on the screen since is left as it is, until its knob reaches it
    lock(&bench.state.decks)[0].strip.trim = before.trim;
    flx4.catch_up();
    assert_eq!(standing(bench).trim, before.trim);
}

#[test]
fn a_controller_unplugged_tells_anew_where_its_controls_stand() {
    let flx4 = Midi::unwired(FLX4);
    let bench = &flx4.bench;
    let before = standing(bench);
    tell_all(&flx4);
    lock(&flx4.controllers.reader).forget(FLX4);
    cable_all(&flx4);
    flx4.catch_up();
    assert_eq!(standing(bench), before, "turned meanwhile, for all Prisme knows");
}

#[test]
fn a_fader_telling_where_it_stands_starts_no_deck() {
    let flx4 = Midi::unwired(FLX4);
    let bench = &flx4.bench;
    bench.load(0, 60.0, None);
    lock(&bench.state.decks)[0].fader_start = true;
    lock(&bench.state.decks)[0].volume = 0.0;
    flx4.stands(FLX4_VOLUME, 127);
    cable_all(&flx4);
    flx4.catch_up();
    assert_eq!((standing(bench).volume, playing(bench)), (1.0, false));
    flx4.stands(FLX4_VOLUME, 0);
    flx4.stands(FLX4_VOLUME, 127);
    bench.run(0.05);
    assert!(playing(bench), "moved, it does");
}

#[test]
fn a_tempo_fader_away_from_its_deck_s_tempo_is_told_until_it_is_brought_there() {
    let flx4 = Midi::plugged(FLX4);
    let bench = &flx4.bench;
    let apart = || flx4.controllers.tempo_faders_apart(&bench.actions, &bench.view());
    bench.load(0, 60.0, None);
    assert_eq!(apart(), [None; MAX_DECKS], "not told where it stands");
    flx4.tap(FLX4_PLAY);
    flx4.tempo_fader(0, 64, 100);
    assert_eq!(apart(), [None; MAX_DECKS], "it drives it");

    let tempo = bench.view().decks[0].pitch;
    crate::actions::deck::set_tempo_range(&bench.state, Some(0), 1.0).unwrap();
    let place = apart()[0].expect("the tempo is nearer the middle in a wider range");
    assert!((place - 100.0 / 127.0).abs() < 0.01, "{place}");
    flx4.tempo_fader(0, 100, 80);
    assert!(apart()[0].is_some_and(|at| at < place), "it goes with the fader");
    assert_eq!(bench.view().decks[0].pitch, tempo);
    flx4.tempo_fader(0, 80, 64);
    assert_eq!(apart(), [None; MAX_DECKS], "there");
    assert!(bench.view().decks[0].pitch < tempo);
}

#[test]
fn a_fader_moved_for_another_deck_is_brought_back_to_the_tempo_before_it_moves_it() {
    let mut s4 = S4::plugged();
    let bench = s4.bench.clone();
    let tempo = || bench.view().decks[0].pitch;
    bench.load(0, 60.0, None);
    s4.press(KEYS, S4_PLAY);
    for at in (1000..=0x800).rev().step_by(40) {
        s4.fader(S4_TEMPO, at);
    }
    let driven = tempo();
    assert!(driven > 1.03, "{driven}");

    s4.press(BROWSE_KEYS, S4_LAYER_C);
    for at in (1000..=3000).step_by(40) {
        s4.fader(S4_TEMPO, at);
    }
    s4.press(BROWSE_KEYS, S4_LAYER_C);
    let apart = || s4.controllers.tempo_faders_apart(&bench.actions, &bench.view())[0];
    assert!(apart().is_some(), "shown away from the tempo");
    s4.fader(S4_TEMPO, 3010);
    assert_eq!(tempo(), driven, "it did not jump");
    for at in (900..=3000).rev().step_by(100) {
        s4.fader(S4_TEMPO, at);
    }
    assert!(tempo() > driven, "brought back, it moves it");
}

#[test]
fn a_fader_drives_its_deck_at_once_after_a_look_at_the_other() {
    let mut s4 = S4::plugged();
    let bench = s4.bench.clone();
    bench.load(0, 60.0, None);
    s4.press(KEYS, S4_PLAY);
    s4.fader(S4_TEMPO, 2000);
    s4.press(BROWSE_KEYS, S4_LAYER_C);
    s4.press(BROWSE_KEYS, S4_LAYER_C);
    let before = bench.view().decks[0].pitch;
    s4.fader(S4_TEMPO, 1000);
    assert!(bench.view().decks[0].pitch > before + 0.02, "not moved meanwhile, however fast");
}

#[test]
fn the_connections_know_what_there_is_to_wire_of_a_controller_plugged_in() {
    let flx4 = Midi::plugged(FLX4);
    *lock(&flx4.controllers.plugged) = vec![FLX4.to_owned()];
    flx4.controllers.show(&flx4.bench.state);
    let plugged = lock(&flx4.bench.state.rig_controllers).clone();
    let [flx4] = &plugged[..] else { panic!("one controller: {plugged:?}") };
    assert_eq!((flx4.controller.key.as_str(), &flx4.controller.decks[..]), ("ddj-flx4", &[0, 1][..]));
    assert!(flx4.controller.two_sides && flx4.controller.mixer);
    assert_eq!(flx4.controller.access, Access::Open);
}

#[test]
fn a_controller_drives_the_decks_its_cables_go_to_and_nothing_without_them() {
    let flx4 = Midi::unwired(FLX4);
    let bench = &flx4.bench;
    bench.load(0, 60.0, None);
    bench.load(1, 60.0, None);
    let plays = || [0, 1].map(|deck| bench.status(deck).playing);
    let wire = |edit: &dyn Fn(&mut prisme_rig::Rig)| {
        bench.state.edit_rig(edit);
        flx4.controllers.follow_cables(bench, &bench.state);
    };
    let own =
        |deck| From::Control { controller: DeviceKey::new("ddj-flx4"), part: ControlPart::Deck { deck } };
    let crossfader = || *lock(&bench.state.crossfader);
    // its two halves
    let slide = |at| [31, 63].map(|half| flx4.send(&[0xb6, half, at]));
    flx4.tap(FLX4_PLAY);
    slide(127);
    assert_eq!((plays(), crossfader()), ([false, false], 0.0), "no cable");

    wire(&|rig| rig.connect(own(0), Sink::Deck { deck: 1 }, 2).unwrap());
    flx4.sent();
    flx4.tap(FLX4_PLAY);
    assert_eq!(plays(), [false, true], "its left side on deck B");
    assert_eq!(flx4.shown(FLX4_PLAY), Some(127), "and lit by it");
    flx4.tap(FLX4_PLAY_B);
    slide(0);
    assert_eq!((plays(), crossfader()), ([false, true], 0.0), "the rest has no cable");

    wire(&|rig| {
        rig.disconnect(&own(0), &Sink::Deck { deck: 1 });
        rig.connect(own(0), Sink::Deck { deck: 0 }, 2).unwrap();
        let mixer = From::Control { controller: DeviceKey::new("ddj-flx4"), part: ControlPart::Mixer };
        rig.connect(mixer, Sink::Mixer, 2).unwrap();
    });
    assert_eq!(flx4.shown(FLX4_PLAY), Some(0), "deck A is stopped");
    flx4.tap(FLX4_PLAY);
    // from where it is heard, in the middle
    slide(64);
    slide(127);
    assert_eq!(plays(), [true, true]);
    assert!(crossfader() > 0.9);

    wire(&|rig| rig.cables.clear());
    flx4.tap(FLX4_PLAY);
    assert_eq!(plays(), [true, true], "cut");
}

#[test]
fn a_flx4_s_headphones_and_master_knobs_drive_prisme_while_the_sound_plays_on_the_computer() {
    let flx4 = Midi::unwired(FLX4);
    let bench = &flx4.bench;
    *lock(&flx4.controllers.plugged) = vec![FLX4.to_owned()];
    flx4.controllers.show(&bench.state);
    let key = DeviceKey::new("ddj-flx4");
    let controller = lock(&bench.state.rig_controllers)[0].controller.clone();
    let its_card = Known {
        key: key.clone(),
        name: FLX4.into(),
        card: None,
        computer: false,
        controller: Some(controller),
    };
    let plays_on = |source: From, device: &DeviceKey| {
        let to = Sink::Output { device: device.clone(), span: Span::pair(0) };
        bench.state.edit_rig(|rig| {
            rig.known = vec![its_card.clone()];
            rig.connect(source.clone(), to.clone(), 2).unwrap();
        });
        flx4.controllers.follow_cables(bench, &bench.state);
    };
    cable_all(&flx4);
    // MASTER LEVEL, HEADPHONES MIX and HEADPHONES LEVEL, to the bottom from the top
    let turn = || {
        for number in [8, 12, 13] {
            for at in [127, 0] {
                for half in [number, number + 32] {
                    flx4.send(&[0xb6, half, at]);
                }
            }
        }
        bench.state.preferences.read(|p| [p.mixer.main_gain, p.mixer.cue_mix, p.mixer.headphone_gain])
    };
    let put_back = || {
        bench.state.update_preferences(|p| {
            (p.mixer.main_gain, p.mixer.cue_mix, p.mixer.headphone_gain) = (0.5, 0.5, 0.5);
        });
    };
    let speakers = DeviceKey::new("speakers");
    for source in [From::Master, From::Headphones] {
        plays_on(source, &speakers);
    }
    put_back();
    assert_eq!(turn(), [0.0, 0.0, 0.0]);
    plays_on(From::Headphones, &key);
    put_back();
    assert_eq!(turn(), [0.0, 0.5, 0.5], "the FLX4 mixes its own headphones");
    plays_on(From::Master, &key);
    put_back();
    assert_eq!(turn(), [0.5, 0.5, 0.5]);
}

#[test]
fn a_side_of_a_controller_cabled_to_two_decks_drives_both() {
    let flx4 = Midi::unwired(FLX4);
    let bench = &flx4.bench;
    bench.load(0, 60.0, None);
    bench.load(1, 60.0, None);
    let left = From::Control { controller: DeviceKey::new("ddj-flx4"), part: ControlPart::Deck { deck: 0 } };
    let to = |deck| Sink::Deck { deck };
    let wire = |edit: &dyn Fn(&mut prisme_rig::Rig)| {
        bench.state.edit_rig(edit);
        flx4.controllers.follow_cables(bench, &bench.state);
    };
    let plays = || [0, 1].map(|deck| bench.status(deck).playing);
    wire(&|rig| [1, 0].iter().for_each(|&deck| rig.connect(left.clone(), to(deck), 2).unwrap()));
    flx4.sent();
    flx4.tap(FLX4_PLAY);
    assert_eq!((plays(), flx4.shown(FLX4_PLAY)), ([true, true], Some(127)));
    wire(&|rig| rig.disconnect(&left, &to(1)));
    flx4.tap(FLX4_PLAY);
    assert_eq!(plays(), [false, true], "deck B is its own again");
}

#[test]
fn a_cable_laid_or_cut_leaves_the_other_controllers_as_they_are() {
    let flx4 = Midi::unwired(FLX4);
    let bench = &flx4.bench;
    let own = |controller, deck| From::Control {
        controller: DeviceKey::new(controller),
        part: ControlPart::Deck { deck },
    };
    let wire = |edit: &dyn Fn(&mut prisme_rig::Rig)| {
        bench.state.edit_rig(edit);
        flx4.controllers.follow_cables(bench, &bench.state);
    };
    wire(&|rig| rig.connect(own("ddj-flx4", 0), Sink::Deck { deck: 0 }, 2).unwrap());
    flx4.sent();
    flx4.send(&[FLX4_PLAY[0], FLX4_PLAY[1], 0x7f]);
    wire(&|rig| rig.connect(own("ddj-sb2", 0), Sink::Deck { deck: 1 }, 2).unwrap());
    // but what keeps it awake, sent every so often
    let sent: Vec<_> = flx4.sent().into_iter().filter(|m| m[0] != 0xf0).collect();
    assert_eq!(sent, Vec::<Vec<u8>>::new(), "it goes on as it was");
    wire(&|rig| rig.cables.clear());
    assert!(!flx4.sent().is_empty(), "its own is cut");
}

#[test]
fn a_flx4_loops_four_beats_and_leads_the_decks_as_its_keys_say() {
    let flx4 = Midi::plugged(FLX4);
    let bench = &flx4.bench;
    bench.load(0, 60.0, Some(120.0));
    bench.load(1, 60.0, Some(120.0));
    flx4.tap(FLX4_PLAY);
    bench.run(1.0);
    flx4.tap(FLX4_4_BEAT_EXIT);
    let looping = || bench.status(0).looping;
    assert_eq!((looping().active, looping().beats), (true, Some(4.0)));
    flx4.tap(FLX4_LOOP_IN);
    assert_eq!(bench.view().decks[0].loop_adjusted, Some(LoopEdge::In), "its wheel moves it");
    flx4.tap(FLX4_4_BEAT_EXIT);
    assert!(!looping().active);

    assert!(bench.status(0).sync.leader);
    flx4.tap(FLX4_PLAY_B);
    flx4.tap(FLX4_SYNC_HELD_B);
    bench.run(0.1);
    assert!(bench.status(1).sync.leader);
}

#[test]
fn beat_fx_play_on_the_channel_selected_and_leave_the_pads_effects_alone() {
    let flx4 = Midi::plugged(FLX4);
    let state = &flx4.bench.state;
    let select = |[status, note]: [u8; 2], on: bool| flx4.send(&[status, note, if on { 0x7f } else { 0 }]);
    let unit = || *lock(&state.unit);
    flx4.tap(FLX4_BEAT_FX);
    assert!(unit().slots[0].enabled && unit().master, "the switch not moved yet: heard all the same");
    flx4.tap(FLX4_BEAT_FX);
    assert!(!unit().slots[0].enabled);
    select(FLX4_CHANNEL_1, true);
    select(FLX4_CHANNEL_2, false);
    flx4.tap(FLX4_BEAT_FX);
    assert!(unit().slots[0].enabled && !unit().master);
    assert_eq!(unit().decks[..2], [true, false]);
    let beats = unit().slots[0].beats;
    flx4.tap(FLX4_BEAT_RIGHT);
    assert_eq!(unit().slots[0].beats, beats * 2.0);

    flx4.send(&[FLX4_PADS_FX_1_B[0], FLX4_PADS_FX_1_B[1], 0x7f]);
    flx4.bench.run(0.1);
    assert_eq!(flx4.bench.status(1).pad_fx, 1, "deck B's own, though the switch is on 1");
}

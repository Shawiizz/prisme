//! The bridge between two devices that do not run at the same rate, even nominally.

use super::*;

/// The level of the loudest channel as it came out against as it went in, in dB.
fn gain_db(o: &Outcome) -> f64 {
    let level = (o.energy[0] / o.frames as f64).sqrt();
    20.0 * (level / (Scenario::level(0) / 2f64.sqrt())).log10()
}

/// What is asked of a bridge from any rate to any other, on clocks as far apart as they come.
fn crosses(written: u32, read: u32) {
    for ppm in [300.0, -300.0] {
        let s = Scenario::new(ppm, 60.0).rates(written, read);
        let o = simulate(&s);
        report(&format!("{written} -> {read}"), &s, &o);
        assert_eq!(count(&o.stream.underruns) + count(&o.stream.overruns), 0, "{ppm} ppm");
        assert_eq!(count(&o.stream.input_underruns) + count(&o.stream.input_dropped), 0, "{ppm} ppm");
        assert!(o.mistaken < 30.0, "{ppm} ppm: {} ppm off after 20 s", o.mistaken);
        let learned = f64::from(o.link.drift_ppm.load(Relaxed));
        assert!((learned - ppm).abs() < 8.0, "{ppm} ppm learned as {learned}");
        assert!(o.step < slope(s.tone, Scenario::level(0), read) * 1.02, "{ppm} ppm: a step of {}", o.step);
        assert!(o.distortion.iter().all(|&db| db < -95.0), "{ppm} ppm: {:?}", o.distortion);
        // the tone keeps its pitch, to a thirtieth of a cent: as many cycles in a second as went in
        let (cycles, from, to) = o.cycles;
        let hertz = f64::from(cycles) / (to - from) * f64::from(read);
        assert!((hertz / s.tone - 1.0).abs() < 20e-6, "{ppm} ppm: a tone of {hertz} Hz");
        let gain = gain_db(&o);
        assert!(gain.abs() < 0.01, "{ppm} ppm: {gain} dB");
        // and what waits is what it is between equal rates, in time: with the period to spare of the
        // first minute
        let delay = o.cushion / written as f32 * 1e3;
        assert!((35.0..38.0).contains(&delay), "{ppm} ppm: {delay} ms");
    }
}

#[test]
fn from_48_to_44_1_khz() {
    crosses(48_000, 44_100);
}

#[test]
fn from_44_1_to_48_khz() {
    crosses(44_100, 48_000);
}

#[test]
fn from_96_to_48_khz() {
    crosses(96_000, 48_000);
}

#[test]
fn from_48_to_96_khz() {
    crosses(48_000, 96_000);
}

#[test]
fn from_192_to_48_khz() {
    crosses(192_000, 48_000);
}

#[test]
fn from_44_1_to_96_khz() {
    crosses(44_100, 96_000);
}

#[test]
fn what_the_lower_rate_cannot_carry_does_not_come_back_folded() {
    for (written, read, tone) in [
        (48_000, 44_100, 23_000.0),
        (96_000, 48_000, 30_000.0),
        (192_000, 48_000, 24_500.0),
        (192_000, 48_000, 91_000.0),
        (192_000, 44_100, 22_500.0),
        (48_000, 16_000, 9_000.0),
    ] {
        let s = Scenario { tone, ..Scenario::new(120.0, 8.0) }.rates(written, read);
        let gain = gain_db(&simulate(&s));
        println!("{tone} Hz from {written} to {read}: {gain:.1} dB");
        assert!(gain < -85.0, "{tone} Hz from {written} to {read}: {gain} dB");
    }
}

#[test]
fn what_both_rates_carry_comes_out_as_loud_as_it_went_in() {
    for (written, read) in [(48_000, 44_100), (44_100, 48_000), (96_000, 48_000), (192_000, 48_000)] {
        for tone in [40.0, 5_000.0, 12_000.0, 18_000.0, 19_000.0] {
            let s = Scenario { tone, ..Scenario::new(-80.0, 6.0) }.rates(written, read);
            let gain = gain_db(&simulate(&s));
            assert!(gain.abs() < 0.1, "{tone} Hz from {written} to {read}: {gain} dB");
        }
    }
}

#[test]
fn a_higher_rate_is_given_no_mirror_of_the_lower_one() {
    for (written, read) in [(44_100, 48_000), (44_100, 96_000), (48_000, 96_000), (48_000, 192_000)] {
        for tone in [1_000.0, 18_000.0, 20_000.0] {
            let s = Scenario { tone, ..Scenario::new(60.0, 8.0) }.rates(written, read);
            let o = simulate(&s);
            println!("{tone} Hz from {written} to {read}: {:.1} dB of anything else", o.distortion[0]);
            assert!(o.distortion[0] < -85.0, "{tone} Hz from {written} to {read}: {:?}", o.distortion);
        }
    }
}

#[test]
fn eight_channels_keep_their_own_sound() {
    for (written, read) in [(192_000, 48_000), (44_100, 48_000)] {
        let s = Scenario { channels: 8, ..Scenario::new(-150.0, 20.0) }.rates(written, read);
        let o = simulate(&s);
        assert_eq!(count(&o.stream.underruns) + count(&o.stream.overruns), 0, "{written} -> {read}");
        for channel in 0..8 {
            let level = (o.energy[channel] / o.frames as f64).sqrt();
            let expected = Scenario::level(channel) / 2f64.sqrt();
            assert!(
                (level - expected).abs() < 0.002 * expected,
                "{written} -> {read}: channel {channel}: {level}"
            );
        }
    }
}

/// Periods of any size on either side, between two rates.
fn by_periods(written: u32, read: u32) {
    for (producer, consumer) in [(128, 128), (128, 1024), (1024, 128), (480, 441), (1024, 1024)] {
        let s = Scenario { jitter: 0.000_4, ..Scenario::new(200.0, 50.0) }
            .rates(written, read)
            .periods(&[producer], &[consumer]);
        let o = simulate(&s);
        let name = format!("{written} -> {read} by {producer}/{consumer}");
        report(&name, &s, &o);
        assert_eq!(count(&o.stream.underruns) + count(&o.stream.overruns), 0, "{name}");
        assert!(o.step < slope(s.tone, Scenario::level(0), read) * 1.02, "{name}: {}", o.step);
        assert!(o.distortion.iter().all(|&db| db < -95.0), "{name}: {:?}", o.distortion);
        assert!(o.mistaken < 30.0, "{name}: {}", o.mistaken);
    }
}

#[test]
fn periods_of_any_size_go_from_48_to_44_1_khz() {
    by_periods(48_000, 44_100);
}

#[test]
fn periods_of_any_size_go_from_44_1_to_96_khz() {
    by_periods(44_100, 96_000);
}

#[test]
fn periods_of_any_size_go_from_192_to_48_khz() {
    by_periods(192_000, 48_000);
}

#[test]
fn devices_with_habits_are_followed_from_one_rate_to_another() {
    for (written, read) in [(44_100, 48_000), (48_000, 44_100), (192_000, 48_000), (48_000, 96_000)] {
        for (habits, kind) in [
            ([Some(Habit::Pairs), None], DeviceKind::Input),
            ([None, Some(Habit::Skips)], DeviceKind::Output),
        ] {
            let s = Scenario { habits, kind, ..Scenario::new(-300.0, 45.0) }.rates(written, read);
            let o = simulate(&s);
            report(&format!("{written} -> {read} {habits:?}"), &s, &o);
            assert_eq!(count(&o.link.underruns) + count(&o.link.overruns), 0, "{written} {habits:?}");
            assert!(o.mistaken < 30.0, "{written} -> {read} {habits:?}: {}", o.mistaken);
            assert!(o.detuned < 700.0, "{written} -> {read} {habits:?}: {}", o.detuned);
        }
    }
}

#[test]
fn a_producer_that_stops_and_comes_back_is_a_quiet_entered_and_left_softly() {
    for (written, read) in [(48_000, 44_100), (44_100, 96_000), (192_000, 48_000)] {
        let stall = Stall { who: Who::Producer, from: 30.0, to: 30.4 };
        let s = Scenario { stalls: vec![stall], ..Scenario::new(80.0, 70.0) }.rates(written, read);
        let o = simulate(&s);
        report(&format!("{written} -> {read} stopped"), &s, &o);
        assert_eq!((count(&o.link.underruns), count(&o.link.overruns)), (1, 0), "{written} -> {read}");
        // counted in frames of the device that reads
        let quiet = count(&o.stream.input_underruns) as f64 / f64::from(read);
        assert!((0.4..0.7).contains(&quiet), "{written} -> {read}: {quiet} s");
        let slope = slope(s.tone, Scenario::level(0), read);
        assert!(o.step < slope * 1.1, "{written} -> {read}: a step of {} against {slope}", o.step);
        assert!(o.distortion.iter().all(|&db| db < -95.0), "{written} -> {read}: {:?}", o.distortion);
        assert!(o.mistaken < 30.0, "{written} -> {read}: {}", o.mistaken);
    }
}

#[test]
fn a_consumer_held_up_cuts_to_its_cushion_without_a_click() {
    for (written, read) in [(48_000, 44_100), (44_100, 96_000), (192_000, 48_000)] {
        let stall = Stall { who: Who::Consumer, from: 30.0, to: 30.3 };
        let s = Scenario { stalls: vec![stall], ..Scenario::new(-60.0, 50.0) }.rates(written, read);
        let o = simulate(&s);
        assert_eq!((count(&o.link.underruns), count(&o.link.overruns)), (0, 1), "{written} -> {read}");
        assert!(o.last_incident < 30.6, "cut {} s late", o.last_incident - 30.3);
        assert!(o.step < slope(s.tone, Scenario::level(0), read) * 1.1, "{written} -> {read}: {}", o.step);
        // what was cut is what came meanwhile, in frames of the main device: the one that reads
        let cut = count(&o.stream.input_dropped) as f64 / f64::from(read);
        assert!((0.27..0.33).contains(&cut), "{written} -> {read}: {cut} s");
    }
}

#[test]
fn what_waits_is_told_in_frames_of_the_main_device_whichever_side_it_is() {
    let told = |kind, written, read| {
        let s = Scenario { kind, ..Scenario::new(0.0, 30.0) }.rates(written, read);
        let o = simulate(&s);
        (o.link.fill_frames.load(Relaxed) as f32, o.cushion / written as f32)
    };
    // an input is read by the main device, an output written by it
    let (frames, seconds) = told(DeviceKind::Input, 192_000, 48_000);
    assert!((frames / 48_000.0 - seconds).abs() < 1e-3, "{frames} frames for {seconds} s");
    let (frames, seconds) = told(DeviceKind::Output, 48_000, 192_000);
    assert!((frames / 48_000.0 - seconds).abs() < 1e-3, "{frames} frames for {seconds} s");
}

#[test]
fn any_pattern_of_calls_leaves_the_bridge_standing_and_its_sound_finite() {
    for (written, read) in [(192_000, 44_100), (8_000, 192_000), (384_000, 8_000), (48_000, 44_100)] {
        let spec = Spec { channels: 2, written, read, kind: DeviceKind::Input };
        let (mut writer, mut reader, _) = bridge(spec, Arc::new(StreamStats::default()));
        let mut noise = sim::Noise(11 + u64::from(written));
        let mut roll = |most: usize| ((noise.next() + 1.0) * 0.5 * most as f64) as usize;
        let mut now = 0u64;
        for call in 0..4_000 {
            now += match roll(20) {
                0 => 0,
                1 => 1_000_000_000,
                n => n as u64 * 700_000,
            };
            if roll(3) > 0 {
                let frames = if roll(40) == 0 { roll(written as usize) } else { roll(written as usize / 40) };
                writer.write(&vec![0.5; 2 * frames], now);
            }
            if roll(5) > 0 {
                let frames = if roll(30) == 0 { roll(30_000) } else { roll(read as usize / 40) };
                let mut out = vec![9.0f32; 2 * frames];
                reader.read(&mut out, now);
                assert!(
                    out.iter().all(|s| s.is_finite() && s.abs() < 2.0),
                    "{written} -> {read}: call {call}"
                );
            }
            assert!(reader.filled <= WINDOW + reader.kernel.taps(), "{written} -> {read}: call {call}");
        }
    }
}

/// How long a period of 10 ms takes at best to be read, in microseconds.
fn cost(written: u32, read: u32, channels: usize) -> f64 {
    let spec = Spec { channels, written, read, kind: DeviceKind::Input };
    let (mut writer, mut reader, _) = bridge(spec, Arc::new(StreamStats::default()));
    let sent: Vec<f32> = (0..written as usize / 100 * channels).map(|n| (n as f32 * 0.1).sin()).collect();
    let mut out = vec![0.0; read as usize / 100 * channels];
    let mut best = f64::MAX;
    for period in 0..600u64 {
        writer.write(&sent, period * 10_000_000);
        let start = Instant::now();
        reader.read(&mut out, period * 10_000_000 + 3_000_000);
        // from the second second on: it plays, and has looked at the calls
        if period > 100 {
            best = best.min(start.elapsed().as_secs_f64() * 1e6);
        }
    }
    assert!(out.iter().any(|&s| s != 0.0));
    best
}

#[test]
fn a_period_is_read_in_a_small_part_of_the_time_it_lasts() {
    for (written, read, channels) in [
        (48_000, 48_000, 2),
        (48_000, 44_100, 2),
        (192_000, 48_000, 2),
        (44_100, 96_000, 2),
        (192_000, 48_000, 8),
    ] {
        let microseconds = cost(written, read, channels);
        println!("{written} -> {read}, {channels} channels: {microseconds:.0} us for 10 ms");
        assert!(microseconds < 2_000.0, "{written} -> {read}: {microseconds} us");
    }
}

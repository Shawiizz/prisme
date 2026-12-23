//! The bridge between devices that call as Windows' shared ones do: skipping a call and making up
//! for it later, or bringing two at once. What waits jumps by a period each time, and none of it is
//! the clocks' doing.

use super::*;

/// Between clocks apart by nothing, a little and a lot: never dry nor over, not even as the sound
/// begins; the clocks known in twenty seconds, and never taken for farther apart than they are; the
/// pitch off by less than anyone hears; the delay below `most` (ms).
fn holds(habits: [Option<Habit>; 2], kind: DeviceKind, most: f32) {
    for ppm in [0.0, 100.0, -100.0, 300.0, -300.0] {
        let s = Scenario { habits, kind, ..Scenario::new(ppm, 120.0) };
        let o = simulate(&s);
        report(&format!("{habits:?}"), &s, &o);
        assert_eq!(count(&o.link.underruns) + count(&o.link.overruns), 0, "{ppm} ppm");
        assert!(o.mistaken < 30.0, "{ppm} ppm: {} ppm off after 20 s", o.mistaken);
        assert!(o.astray < ppm.abs().max(240.0) + 60.0, "{ppm} ppm: once taken for {}", o.astray);
        assert!(o.detuned < 700.0, "{ppm} ppm: the pitch {} ppm off", o.detuned);
        assert!(o.step < slope(s.tone, Scenario::level(0), s.rate) * 1.02, "{ppm} ppm: {}", o.step);
        let delay = o.cushion / RATE as f32 * 1e3;
        assert!(delay < most, "{ppm} ppm: {delay} ms of delay");
    }
}

#[test]
fn an_output_that_skips_calls_is_fed_without_a_break() {
    holds([None, Some(Habit::Skips)], DeviceKind::Output, 28.0);
}

#[test]
fn a_main_output_that_skips_calls_feeds_the_others_without_a_break() {
    // what it is to write comes as late as its calls: a period more has to wait
    holds([Some(Habit::Skips), None], DeviceKind::Output, 39.0);
}

#[test]
fn an_input_that_brings_two_calls_at_once_is_read_without_a_break() {
    holds([Some(Habit::Pairs), None], DeviceKind::Input, 39.0);
}

#[test]
fn an_input_and_a_main_output_that_both_have_their_habits_do_as_well() {
    holds([Some(Habit::Pairs), Some(Habit::Skips)], DeviceKind::Input, 39.0);
}

#[test]
fn two_outputs_that_both_skip_calls_do_as_well() {
    holds([Some(Habit::Skips), Some(Habit::Skips)], DeviceKind::Output, 39.0);
}

#[test]
fn whichever_side_begins_first_the_sound_begins_without_a_break() {
    for (who, kind) in [
        (Who::Producer, DeviceKind::Input),
        (Who::Consumer, DeviceKind::Input),
        (Who::Producer, DeviceKind::Output),
        (Who::Consumer, DeviceKind::Output),
    ] {
        for habits in [[None, None], [Some(Habit::Pairs), Some(Habit::Skips)]] {
            // the other has been calling for most of a second
            let late = Stall { who, from: 0.0, to: 0.8 };
            let s = Scenario { stalls: vec![late], habits, kind, ..Scenario::new(-120.0, 40.0) };
            let o = simulate(&s);
            assert_eq!(count(&o.link.underruns) + count(&o.link.overruns), 0, "{kind:?} {habits:?}");
            assert!(o.mistaken < 30.0, "{kind:?} {habits:?}: {} ppm off", o.mistaken);
            assert!(o.cushion < 0.05 * RATE as f32, "{kind:?} {habits:?}: {} frames", o.cushion);
        }
    }
}

#[test]
fn periods_lost_by_a_device_are_not_taken_for_its_clock() {
    // one in 25 s: the time a figure of the clocks takes to be forgotten
    let lost =
        |who| (1..6).map(move |n| Stall { who, from: 25.0 * f64::from(n), to: 25.0 * f64::from(n) + 0.01 });
    for who in [Who::Producer, Who::Consumer] {
        let s = Scenario { stalls: lost(who).collect(), ..Scenario::new(70.0, 150.0) };
        let o = simulate(&s);
        report("lost periods", &s, &o);
        // ten milliseconds less in the ring each time may be too little; ten more are not too much
        let most = if who == Who::Producer { 5 } else { 0 };
        assert!(count(&o.link.underruns) <= most, "{} times dry", count(&o.link.underruns));
        assert_eq!(count(&o.link.overruns), 0);
        assert!(o.mistaken < 30.0, "{} ppm off", o.mistaken);
        assert!(o.detuned < 700.0, "the pitch {} ppm off", o.detuned);
    }
}

#[test]
fn what_the_calls_need_is_learned_from_them_and_costs_a_calm_device_nothing() {
    let delay = |habits| {
        let o = simulate(&Scenario { habits, jitter: 0.000_5, ..Scenario::new(20.0, 150.0) });
        assert_eq!(count(&o.link.underruns) + count(&o.link.overruns), 0, "{habits:?}");
        o.cushion / RATE as f32 * 1e3
    };
    let calm = delay([None, None]);
    // an output that skips a call finds what it did not take: it needs no more
    assert!((delay([None, Some(Habit::Skips)]) - calm).abs() < 1.0);
    assert!(delay([Some(Habit::Skips), None]) > calm + 9.0);
    assert!(calm < 25.0, "{calm} ms");
}

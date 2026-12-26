// SPDX-License-Identifier: GPL-3.0-only

//! What is played, against a timer that does with the entries what the manual of the chip says.

use oxiflipper_edges::{
    Beat, Bursts, Entry, Left, Levels as Written, PER_MICRO, Plan, Progress, Queue, Tick, Waves, Width, field::Watch,
};
use oxiflipper_infrared::{Decoder, Found, SILENCE};
use oxiflipper_signal::{Carrier, Decoder as _, Level, Pulse};
use proptest::prelude::*;

const RING: usize = 32;

/// What a pin does, in beats of the clock or in ticks.
type Levels = Vec<(Level, u64)>;

fn put(levels: &mut Levels, level: Level, length: u64) {
    match levels.last_mut() {
        _ if length == 0 => {}
        Some((last, before)) if *last == level => *before += length,
        _ => levels.push((level, length)),
    }
}

/// Plays it as the driver does: DMA goes round a ring, and each time the writer comes, some places are free again. Gives
/// what the pin did, and how that ended.
fn play<P: Plan>(
    mut plan: P,
    pulses: &[Pulse],
    mut comes_after: impl FnMut() -> u32,
    mut turn: impl FnMut(&mut Levels, Entry),
) -> (Levels, Progress) {
    let mut ring = [plan.rest(); RING];
    let mut queue = Queue::new(RING as u32, plan.ahead());
    let mut pulses = pulses.iter();
    let mut levels = Levels::new();
    let (mut taken, mut next_time, mut is_ended) = (0, 0, false);
    loop {
        queue.follow((RING - taken % RING) as u32);
        let progress = queue.progress();
        if progress == Progress::Over || (progress == Progress::Late && !is_ended) {
            return (levels, progress);
        }
        let mut count = 0;
        while count < queue.room() {
            if let Some(entry) = plan.next() {
                let (time, pin) = queue.place(count);
                (ring[time].time, ring[pin].pin) = (entry.time, entry.pin);
                count += 1;
            } else if let Some(pulse) = pulses.next() {
                plan.feed(*pulse);
            } else if is_ended {
                break;
            } else {
                plan.end();
                is_ended = true;
            }
        }
        let (time, pin) = queue.place(count);
        (ring[time].time, ring[pin].pin) = (plan.rest().time, plan.rest().pin);
        queue.wrote(count);

        if taken == 0 && plan.ahead() == 1 {
            next_time = ring[0].time;
            taken = 1;
        }
        for _ in 0..comes_after() {
            let entry = ring[taken % RING];
            let time = if plan.ahead() == 1 { core::mem::replace(&mut next_time, entry.time) } else { entry.time };
            taken += 1;
            queue.follow((RING - taken % RING) as u32);
            if queue.progress() == Progress::Over {
                break;
            }
            turn(&mut levels, Entry { time, pin: entry.pin });
        }
    }
}

fn wave(at_rest: Level) -> impl FnMut(&mut Levels, Entry) {
    move |levels, Entry { time, pin }| {
        let length = u64::from(time) + 1;
        let rest = length.min(pin.into());
        put(levels, at_rest, rest);
        put(levels, !at_rest, length - rest);
    }
}

fn burst(beat: Beat) -> impl FnMut(&mut Levels, Entry) {
    move |levels, Entry { time, pin }| {
        let level = if pin == Bursts::mode(Level::High) { Level::High } else { Level::Low };
        put(levels, level, (u64::from(time) + 1) * u64::from(beat.period));
    }
}

fn joined(pulses: &[Pulse], beats: u64) -> Levels {
    let mut levels = Levels::new();
    for pulse in pulses {
        put(&mut levels, pulse.level(), u64::from(pulse.length()) * beats);
    }
    levels
}

/// The most that an edge is off from where it should be.
fn furthest(played: &Levels, wanted: &Levels) -> u64 {
    assert_eq!(played.len(), wanted.len(), "{played:?} {wanted:?}");
    let (mut here, mut there) = (0, 0);
    played.iter().zip(wanted).fold(0, |most, ((level, length), (wanted, should))| {
        assert_eq!(level, wanted);
        here += length;
        there += should;
        most.max(here.abs_diff(there))
    })
}

fn any_pulses(lengths: impl Strategy<Value = u32>) -> impl Strategy<Value = Vec<Pulse>> {
    let level = any::<bool>().prop_map(|is_high| if is_high { Level::High } else { Level::Low });
    prop::collection::vec((level, lengths).prop_map(|(level, length)| Pulse::new(level, length)), 0..200)
}

proptest! {
    #[test]
    fn a_pin_does_what_the_pulses_say(
        pulses in any_pulses(prop_oneof![1_u32..100, 1_u32..70_000, 1_u32..3_000_000]),
        steps in prop::collection::vec(1_u32..(RING as u32 / 2), 1..50),
        is_wide in any::<bool>(),
    ) {
        let width = if is_wide { Width::ThirtyTwo } else { Width::Sixteen };
        let mut steps = steps.into_iter().cycle();
        for at_rest in [Level::Low, Level::High] {
            let mut wanted = joined(&pulses, 1);
            if wanted.first().is_some_and(|(level, _)| *level != at_rest) {
                wanted.insert(0, (at_rest, 1));
            }
            // At the end nobody can tell the last rest from the one that follows.
            wanted.pop_if(|(level, _)| *level == at_rest);
            let plan = Waves::new(Tick::Microsecond, width, at_rest);
            let (mut played, end) = play(plan, &pulses, || steps.next().unwrap_or(1), wave(at_rest));
            played.pop_if(|(level, _)| *level == at_rest);
            prop_assert_eq!(end, Progress::Over);
            // A level of more than 65 ms has a notch of one tick in it on the small timer.
            if is_wide || pulses.iter().all(|pulse| pulse.length() < 300) {
                prop_assert_eq!(played, wanted);
            }
        }
    }

    #[test]
    fn a_pin_without_a_timer_does_what_the_pulses_say(
        pulses in any_pulses(prop_oneof![2_u32..100, 2_u32..70_000, 2_u32..3_000_000]),
        steps in prop::collection::vec(1_u32..(RING as u32 / 2), 1..50),
    ) {
        let mut steps = steps.into_iter().cycle();
        let mut wanted = joined(&pulses, 1);
        wanted.pop_if(|(level, _)| *level == Level::Low);
        let (mut played, end) = play(Written::new(3, 4), &pulses, || steps.next().unwrap_or(1), |levels, entry| {
            put(levels, if entry.pin == 4 { Level::High } else { Level::Low }, u64::from(entry.time) + 1);
        });
        played.pop_if(|(level, _)| *level == Level::Low);
        prop_assert_eq!(end, Progress::Over);
        prop_assert_eq!(played, wanted);
    }

    #[test]
    fn a_carrier_is_switched_at_the_nearest_wave_however_long_it_takes(
        pulses in any_pulses(prop_oneof![1_u32..100, 1_u32..20_000, 1_u32..3_000_000]),
        frequency in 10_000_u32..=1_000_000,
        steps in prop::collection::vec(1_u32..(RING as u32 / 2), 1..50),
    ) {
        let beat = Beat::new(Carrier { frequency, duty: 330_000 }).expect("it is in the range");
        let mut steps = steps.into_iter().cycle();
        // One that is shorter than a wave may not be there at all, so the others make the row.
        let wave_in_micros = u32::from(beat.period).div_ceil(PER_MICRO);
        let pulses: Vec<Pulse> = pulses.into_iter().filter(|pulse| pulse.length() > wave_in_micros).collect();
        let (played, end) =
            play(Bursts::new(beat, Level::Low), &pulses, || steps.next().unwrap_or(1), burst(beat));
        prop_assert_eq!(end, Progress::Over);
        prop_assert!(furthest(&played, &joined(&pulses, PER_MICRO.into())) <= u64::from(beat.period / 2));
    }

    #[test]
    fn what_is_left_is_known_however_long_a_reader_with_another_clock_listens(
        entries in prop::collection::vec(1_u64..100_000, 1..500),
        gaps in prop::collection::vec(1_u64..200_000, 1..20),
        // In thousandths.
        faster in -5_i64..=5,
    ) {
        let all: u64 = entries.iter().sum();
        let longest_gap = gaps.iter().copied().max().unwrap_or(0);
        let mut left = Left::new(0);
        entries.iter().for_each(|entry| left.wrote(*entry));
        let start = 1 << 40;
        left.start(start);
        let (mut now, mut ends_at, mut entries) = (start, 0, entries.iter().peekable());
        for gap in gaps.iter().cycle() {
            now += gap;
            let played = (now - start) * 1000_u64.strict_add_signed(faster) / 1000;
            if played >= all {
                break;
            }
            left.follow(now, core::iter::from_fn(|| {
                entries.next_if(|entry| ends_at + **entry <= played).inspect(|entry| ends_at += **entry).copied()
            }));
            left.is_at(entries.peek().map_or(0, |entry| **entry));
            // Off by the time between two looks, and by what the clocks differ in one entry. It never adds up.
            prop_assert!(left.until_over().abs_diff(all - played) <= longest_gap + 100_000 / 100);
        }
    }

    #[test]
    fn a_writer_that_is_late_leaves_the_pin_at_rest(late_at in 1_u32..30, ahead in any::<bool>()) {
        let pulses: Vec<Pulse> = (1..=500).flat_map(|at| [Pulse::high(1000 + at), Pulse::low(1000 + at)]).collect();
        let mut visits = 0;
        let comes_after = || {
            visits += 1;
            if visits == late_at { 100 } else { 5 }
        };
        let (played, end) = if ahead {
            let beat = Beat::new(Carrier { frequency: 1_000_000, duty: 500_000 }).expect("it is in the range");
            play(Bursts::new(beat, Level::Low), &pulses, comes_after, burst(beat))
        } else {
            play(Waves::new(Tick::Microsecond, Width::ThirtyTwo, Level::Low), &pulses, comes_after, wave(Level::Low))
        };
        prop_assert_ne!(end, Progress::Playing);
        let beats = if ahead { PER_MICRO.into() } else { 1 };
        let mut wanted = joined(&pulses, beats);
        if !ahead {
            wanted.insert(0, (Level::Low, 1));
        }
        prop_assert!(played.len() < wanted.len());
        prop_assert_eq!(played.as_slice(), &wanted[..played.len()]);
    }
}

const MILLI: u64 = 1000 * PER_MICRO as u64;

#[test]
fn what_is_left_stays_when_the_reader_goes_away() {
    let mut left = Left::new(0);
    (0..10).for_each(|_| left.wrote(5 * MILLI));
    left.start(0);
    left.is_at(5 * MILLI);
    left.follow(MILLI, core::iter::empty());
    assert_eq!(left.until_over(), 49 * MILLI);
    // Our clock goes on for a minute, and nothing of the card goes out but maybe the entry that it is at.
    left.follow(60_000 * MILLI, core::iter::empty());
    assert_eq!(left.until_over(), 45 * MILLI);
}

#[test]
fn a_reader_is_there_from_its_first_waves_and_gone_when_it_was_quiet_for_a_while() {
    let start = 1 << 40;
    let mut watch = Watch::new(start);
    // The count goes around under way.
    let mut waves = u32::MAX - 1000;
    let mut look = |at: u64, per_milli: u32| {
        waves = waves.wrapping_add(10 * per_milli);
        watch.look(waves, start + at * MILLI)
    };
    // The noise of an antenna, and the field of a phone, which is NFC.
    assert!(!look(10, 0) && !look(20, 3) && !look(30, 13_560));
    assert!(look(40, 125) && look(50, 134));
    // It stops for a moment, and then for good.
    assert!((60..150).step_by(10).all(|at| look(at, 0)));
    assert!(!look(150, 0) && !look(160, 0));
    assert!(look(170, 125));
}

#[test]
fn what_upstream_sends_says_the_same_after_it_was_played() {
    let beat = Beat::new(Carrier { frequency: 38_000, duty: 330_000 }).expect("it is in the range");
    let mut heard = 0;
    for case in oxiflipper_golden::open("infrared/encode").cases() {
        let pulses: Vec<Pulse> = case
            .pulses("frame")
            .into_iter()
            .map(|length| Pulse::new(if length > 0 { Level::High } else { Level::Low }, length.unsigned_abs()))
            .collect();
        let (played, end) = play(Bursts::new(beat, Level::Low), &pulses, || 9, burst(beat));
        assert_eq!(end, Progress::Over);
        let played = played.into_iter().map(|(level, beats)| Pulse::new(level, (beats / u64::from(PER_MICRO)) as u32));
        let expected = hear(pulses);
        assert!(!expected.is_empty(), "{}", case.name());
        assert_eq!(hear(played), expected, "{}", case.name());
        heard += 1;
    }
    assert!(heard > 0);
}

fn hear(pulses: impl IntoIterator<Item = Pulse>) -> Vec<Found> {
    let mut decoder = Decoder::default();
    let mut found = Vec::new();
    for pulse in pulses {
        if pulse.length() > SILENCE {
            found.extend(decoder.silence());
        }
        found.extend(decoder.feed(pulse));
    }
    found.extend(decoder.silence());
    found
}

#[test]
fn a_reader_of_cards_sees_whole_waves_of_its_field() {
    // The cycles of FSK, which are 8 and 10 waves, and a recording whose lengths are no whole number of them.
    let pulses = [32, 32, 40, 40, 33, 31, 37, 43].map(Some).into_iter().flatten().enumerate();
    let pulses: Vec<Pulse> =
        pulses.map(|(at, length)| Pulse::new(if at % 2 == 0 { Level::Low } else { Level::High }, length)).collect();
    let plan = Waves::new(Tick::FieldWave, Width::ThirtyTwo, Level::Low);
    let (played, _) = play(plan, &pulses, || 3, wave(Level::Low));
    let lengths: Vec<u64> = played.iter().map(|(_, waves)| *waves).collect();
    assert_eq!(lengths, [4, 4, 5, 5, 4, 4, 5, 5]);
}

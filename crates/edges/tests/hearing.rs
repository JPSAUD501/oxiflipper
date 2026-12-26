// SPDX-License-Identifier: GPL-3.0-only

//! Pulses out of the times at which a pin moved, whenever somebody looks.

use oxiflipper_edges::Edges;
use oxiflipper_infrared::{Decoder, Found, Protocol, SILENCE};
use oxiflipper_signal::{Decoder as _, Level, Pulse};
use proptest::prelude::*;

/// The two rings, and a reader that comes at these moments. It gives what it heard by the last one.
fn hear(rose: &[u32], fell: &[u32], start: u32, looks: &[u32]) -> Vec<Pulse> {
    let mut edges = Edges::new();
    let (mut rose, mut fell) = (rose.iter().peekable(), fell.iter().peekable());
    let mut heard = Vec::new();
    for look in looks {
        loop {
            for (ring, inbox) in [(&mut rose, &mut edges.rose), (&mut fell, &mut edges.fell)] {
                let mut count = 0;
                for place in inbox.space() {
                    let is_over = |at: &&u32| at.wrapping_sub(start) <= look.wrapping_sub(start);
                    let Some(at) = ring.next_if(is_over) else { break };
                    *place = *at;
                    count += 1;
                }
                inbox.came(count);
            }
            let before = heard.len();
            while !edges.is_hungry()
                && let Some(pulse) = edges.next(*look)
            {
                heard.push(pulse);
            }
            heard.extend(edges.next(*look));
            if heard.len() == before {
                break;
            }
        }
    }
    heard
}

fn lengths(pulses: &[Pulse]) -> Vec<(Level, u32)> {
    pulses.iter().map(|pulse| (pulse.level(), pulse.length())).collect()
}

proptest! {
    #[test]
    fn every_pulse_is_heard_once_and_whole(
        start in any::<u32>(),
        lengths_sent in prop::collection::vec(prop_oneof![3 => 1_u32..50, 1 => 0_u32..2, 1 => 1_u32..1_000_000], 1..300),
        gaps in prop::collection::vec(1_u32..3000, 1..20),
    ) {
        let (mut rose, mut fell) = (vec![], vec![]);
        let mut at = start;
        // Where the level changes for good. Two changes in the same microsecond are none.
        let mut changes: Vec<u32> = vec![];
        for (count, length) in lengths_sent.iter().enumerate() {
            if count % 2 == 0 { rose.push(at) } else { fell.push(at) }
            if changes.last() == Some(&at) { changes.pop(); } else { changes.push(at) }
            at = at.wrapping_add(*length);
        }
        let end = at.wrapping_sub(start);
        let mut looks = vec![];
        let (mut look, mut gap) = (0, gaps.iter().cycle());
        while look <= end {
            looks.push(start.wrapping_add(look));
            look += gap.next().unwrap_or(&1) + end / 1000;
        }
        looks.push(start.wrapping_add(end + 1));
        let mut level = Level::High;
        let wanted: Vec<(Level, u32)> = changes.windows(2).map(|pair| {
            let pulse = (level, pair[1].wrapping_sub(pair[0]));
            level = !level;
            pulse
        }).collect();
        prop_assert_eq!(lengths(&hear(&rose, &fell, start, &looks)), wanted);
    }
}

#[test]
fn an_edge_that_the_timer_missed_takes_its_partner_along() {
    // It rose at 300 as well, too shortly before it fell again.
    let heard = hear(&[100, 400], &[200, 301, 500], 0, &[1000]);
    assert_eq!(heard, [Pulse::high(100), Pulse::low(200), Pulse::high(100)]);
}

#[test]
fn a_silence_is_said_once_and_only_while_the_pin_is_low() {
    let mut edges = Edges::new();
    let say = |edges: &mut Edges, level: Level, at: u32| {
        let inbox = if level == Level::High { &mut edges.rose } else { &mut edges.fell };
        inbox.space()[0] = at;
        inbox.came(1);
    };
    say(&mut edges, Level::High, 0);
    assert_eq!(edges.next(200_000), None);
    assert!(!edges.is_silence(200_000, 150_000), "it is still high");
    say(&mut edges, Level::Low, 200_000);
    assert_eq!(edges.next(200_001), Some(Pulse::high(200_000)));
    assert!(!edges.is_silence(349_999, 150_000));
    assert!(edges.is_silence(350_000, 150_000));
    assert!(!edges.is_silence(360_000, 150_000), "it was said");
    say(&mut edges, Level::High, 500_000);
    assert_eq!(edges.next(500_001), Some(Pulse::low(300_000)));
}

#[test]
fn a_level_that_lasts_longer_than_the_counter_is_the_longest_that_there_is() {
    let mut edges = Edges::new();
    edges.fell.space()[0] = 0;
    edges.fell.came(1);
    assert_eq!(edges.next(1), None);
    let mut now = 0_u32;
    for _ in 0..500 {
        now = now.wrapping_add(10_000_000);
        edges.is_silence(now, 150_000);
    }
    edges.rose.space()[0] = now;
    edges.rose.came(1);
    assert_eq!(edges.next(now.wrapping_add(1)), Some(Pulse::low(Pulse::LONGEST)));
}

#[test]
fn nothing_is_made_of_what_was_before_a_loss_and_what_came_after() {
    let mut edges = Edges::new();
    edges.rose.space()[0] = 100;
    edges.rose.came(1);
    assert_eq!(edges.next(200), None);
    edges.lose(300);
    edges.fell.space()[0] = 5000;
    edges.fell.came(1);
    assert_eq!(edges.next(6000), None);
    edges.rose.space()[0] = 7000;
    edges.rose.came(1);
    assert_eq!(edges.next(8000), Some(Pulse::low(2000)));
}

#[test]
fn whoever_waits_for_a_silence_after_a_loss_gets_one_also_when_nothing_moves() {
    let mut edges = Edges::new();
    assert!(!edges.is_silence(400_000, 150_000), "nothing was heard yet that could be over");
    edges.rose.space()[0] = 400_000;
    edges.rose.came(1);
    assert_eq!(edges.next(400_100), None);
    // The rest of that signal is gone, with its last edge.
    edges.lose(500_000);
    assert!(!edges.is_silence(649_999, 150_000));
    assert!(edges.is_silence(650_000, 150_000));
    assert!(!edges.is_silence(900_000, 150_000), "it was said");
    edges.rose.space()[0] = 1_000_000;
    edges.rose.came(1);
    edges.fell.space()[0] = 1_009_000;
    edges.fell.came(1);
    assert_eq!(edges.next(1_010_000), Some(Pulse::high(9000)), "and the next signal is whole");
    assert!(edges.is_silence(1_159_000, 150_000));
}

#[test]
fn what_upstream_recorded_is_heard_as_it_was() {
    let mut messages = 0;
    for case in oxiflipper_golden::open("infrared/decode").cases() {
        let pulses = case.pulses("pulses");
        let mut edges = Edges::new();
        let mut decoder = Decoder::default();
        let mut found: Vec<Found> = Vec::new();
        let mut now = u32::MAX - 1_000_000;
        // The light is on at a positive length, and one of the same sign after it goes on with it.
        let mut is_on = pulses.first().is_none_or(|length| *length < 0);
        for length in &pulses {
            if is_on != (*length > 0) {
                is_on = !is_on;
                let inbox = if is_on { &mut edges.rose } else { &mut edges.fell };
                inbox.space()[0] = now;
                inbox.came(1);
            }
            now = now.wrapping_add(length.unsigned_abs());
            while let Some(pulse) = edges.next(now.wrapping_sub(1)) {
                found.extend(decoder.feed(pulse));
            }
            if edges.is_silence(now, SILENCE) {
                found.extend(decoder.silence());
            }
        }
        let inbox = if is_on { &mut edges.fell } else { &mut edges.rose };
        inbox.space()[0] = now;
        inbox.came(1);
        found.extend(edges.next(now.wrapping_add(1)).and_then(|pulse| decoder.feed(pulse)));
        found.extend(decoder.silence());
        let mut names: Vec<&str> = case.all("message").map(|text| text.split(' ').next().unwrap_or_default()).collect();
        // Upstream wants a longer silence than there is between these codes, and hears only the last. We hear them all.
        match case.name() {
            "SIRC20 0x1FFF 0x7F, held" | "audio 578 Vol_up" => names = vec![names[0]; 3],
            "audio 421 Play" => names = vec![names[0]; 2],
            _ => {}
        }
        assert_eq!(found.len(), names.len(), "{}", case.name());
        for (found, name) in found.iter().zip(names) {
            assert_eq!(found.message.protocol(), Protocol::named(name).expect("it is known"), "{}", case.name());
        }
        messages += found.len();
    }
    assert!(messages > 0);
}

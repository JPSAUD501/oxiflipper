// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_header::{Bits, Moment, Unread, Wiegand};

/// What comes out when somebody listens all the time, for bits with the time before each in microseconds.
fn hear(falls: impl IntoIterator<Item = (bool, u64)>) -> Vec<Result<Bits, Unread>> {
    let (mut wiegand, mut now, mut heard) = (Wiegand::new(), 1_000_000, Vec::new());
    for (is_one, gap) in falls {
        now += gap;
        heard.extend(wiegand.fell(is_one, at(now)));
    }
    assert_eq!(wiegand.quiet(at(now + 24_900)), None);
    heard.extend(wiegand.quiet(at(now + 25_100)));
    assert_eq!(wiegand.wait(at(now + 25_100)), None);
    heard
}

/// The clock of the core goes round every 67 s, and the slow one counts in 30 us.
fn at(micros: u64) -> Moment {
    Moment { ticks: micros * 32_768 / 1_000_000, beats: (micros * 64) as u32 }
}

fn code(value: u64, count: u8, gap: u64) -> impl Iterator<Item = (bool, u64)> + Clone {
    (0..count).rev().map(move |place| (value >> place & 1 == 1, gap))
}

#[test]
fn a_code_is_all_that_came_before_a_silence() {
    let long = 0x8123_4567_89AB_CDEF;
    for (value, count) in [(0xB, 4), (0xE1, 8), (0x216_611E, 26), (0x1F_FFFF_FFFF, 37), (long, 64)] {
        for gap in [200, 1_000, 2_000, 20_000] {
            assert_eq!(hear(code(value, count, gap)), [Ok(Bits { value, count })]);
        }
    }
}

/// Nobody asked between the two, as while a picture is drawn, and the second one has a time of its own.
#[test]
fn two_codes_are_told_apart_by_their_times() {
    let second = code(7, 4, 2_000).enumerate().map(|(place, (bit, gap))| (bit, if place == 0 { 30_000 } else { gap }));
    let heard = hear(code(0x216_611E, 26, 1_000).chain(second));
    assert_eq!(heard, [Ok(Bits { value: 0x216_611E, count: 26 }), Ok(Bits { value: 7, count: 4 })]);
}

#[test]
fn what_is_no_code_says_why() {
    let card = || code(0x2_1661_1E00, 34, 1_000);
    // One bit in the middle is lost, or a second code comes after 5 ms.
    let holed = card().enumerate().filter(|(place, _)| *place != 9);
    let holed = holed.map(|(place, (bit, gap))| (bit, if place == 10 { gap * 2 } else { gap }));
    assert_eq!(hear(holed), [Err(Unread::Lost)]);
    let next = card().take(26).enumerate().map(|(place, (bit, gap))| (bit, if place == 0 { 5_000 } else { gap }));
    assert_eq!(hear(card().take(26).chain(next)), [Err(Unread::Lost)]);
    assert_eq!(hear(card().chain(card())), [Err(Unread::TooMany)]);
    assert_eq!(hear(card().take(25)), [Err(Unread::Length(25))]);
    // A second reader speaks right after each bit of the first one.
    for after in [50, 300, 600] {
        let both = card().take(26).flat_map(|(bit, gap)| [(bit, gap - after), (!bit, after)]);
        assert_eq!(hear(both), [Err(Unread::Mixed)]);
    }
}

/// One that counts in milliseconds is often a whole one late.
#[test]
fn a_reader_that_keeps_no_time_is_heard() {
    let card = code(0x216_611E, 26, 0).enumerate().map(|(place, (bit, _))| (bit, 1_000 + place as u64 % 3 * 500));
    assert_eq!(hear(card), [Ok(Bits { value: 0x216_611E, count: 26 })]);
}

#[test]
fn what_nobody_saw_spoils_only_its_own_code() {
    let mut wiegand = Wiegand::new();
    assert_eq!(wiegand.fell(true, at(1_000)), None);
    wiegand.missed(at(2_000));
    assert_eq!(wiegand.fell(true, at(3_000)), None);
    assert_eq!(wiegand.fell(true, at(40_000)), Some(Err(Unread::Lost)));
    for place in 1..4 {
        assert_eq!(wiegand.fell(false, at(40_000 + place * 1_000)), None);
    }
    assert_eq!(wiegand.quiet(at(70_000)), Some(Ok(Bits { value: 8, count: 4 })));
}

// SPDX-License-Identifier: GPL-3.0-only

//! The field while a blank is written, against that of Momentum for the same blocks.

use oxiflipper_golden::{Golden, pack_pulses};
use oxiflipper_rfid::{Progress, Writing, t5577};
use oxiflipper_signal::{Level, Pulse};

use crate::card;

const CARD: &str = "EM4100 5800856402";
const OLD: Option<u32> = Some(0x1234_5678);
const NEW: Option<u32> = Some(0xCAFE_BABE);

fn field(write: impl Iterator<Item = Pulse>) -> String {
    let signed = |pulse: Pulse| {
        let length = pulse.length() as i32;
        if pulse.level() == Level::High { length } else { -length }
    };
    pack_pulses(&write.map(signed).collect::<Vec<_>>())
}

/// What upstream does for one block after the other, without the stop in between.
fn blocks(golden: &Golden, names: &[&str]) -> String {
    let mut all: Vec<i32> = Vec::new();
    for name in names {
        let case = golden.cases().iter().find(|case| case.name() == *name).expect("it is recorded");
        // The first reset comes after each block, and the second one only after the last. One gap is part of both.
        if !all.is_empty() {
            all.truncate(all.len() - 4);
            *all.last_mut().expect("there is a gap") = -144;
        }
        all.extend(case.pulses("field"));
    }
    pack_pulses(&all)
}

#[test]
fn a_t5577_is_written_with_every_kind_of_password() {
    let golden = oxiflipper_golden::open("lfrfid_tools/t5577");
    let image = card(CARD).t5577().expect("a reader hears it");
    let write = |old, new| field(image.write(old, new).expect("it has place for a password"));

    let plain = ["1 FFAA2004", "2 54C480A0", "0 00148040"];
    assert_eq!(write(None, None), blocks(&golden, &plain));

    // The password is there before the card asks for it.
    let locked = ["1 FFAA2004", "2 54C480A0", "7 12345678", "0 00148050"];
    assert_eq!(write(None, OLD), blocks(&golden, &locked));

    let same = ["1 FFAA2004 with 12345678", "2 54C480A0 with 12345678", "0 00148050 with 12345678"];
    assert_eq!(write(OLD, OLD), blocks(&golden, &same));

    // From the moment that block 7 has the new one, the card wants that.
    let changed = [
        "1 FFAA2004 with 12345678",
        "2 54C480A0 with 12345678",
        "7 CAFEBABE with 12345678",
        "0 00148050 with CAFEBABE",
    ];
    assert_eq!(write(OLD, NEW), blocks(&golden, &changed));
    let opened = [
        "1 FFAA2004 with 12345678",
        "2 54C480A0 with 12345678",
        "7 00000000 with 12345678",
        "0 00148040 with 00000000",
    ];
    assert_eq!(write(OLD, None), blocks(&golden, &opened));
}

#[test]
fn a_password_is_taken_away() {
    let golden = oxiflipper_golden::open("lfrfid_tools/t5577");
    let expected = blocks(&golden, &["7 00000000 with 12345678", "0 00148040 with 00000000"]);
    assert_eq!(field(t5577::unlock(0x1234_5678)), expected);
}

/// It sends all eight blocks, and the password would be the last one.
#[test]
fn an_instafob_gets_no_password() {
    let image = card("InstaFob 0010706012345678").t5577().expect("a reader hears it");
    assert!(image.write(None, OLD).is_none());
    assert!(image.write(None, None).is_some());
}

#[test]
fn an_em4305_is_written() {
    let golden = oxiflipper_golden::open("lfrfid_tools/em4305");
    let mut expected: Vec<i32> = Vec::new();
    for name in ["5 200455FF", "6 0501232A", "4 0001805F"] {
        let case = golden.cases().iter().find(|case| case.name() == name).expect("it is recorded");
        let word = case.pulses("field");
        // The field stays on from one word to the next.
        let before = expected.pop().unwrap_or(0);
        expected.push(before + word[0]);
        expected.extend(&word[1..]);
    }
    let image = card(CARD).em4305().expect("the chip sends it");
    assert_eq!(field(image.write()), pack_pulses(&expected));
}

#[test]
fn a_write_is_over_when_the_card_says_what_it_should() {
    let other = card("EM4100 0000000000");
    let mut writing = Writing::new(&card(CARD)).expect("a reader hears it");
    assert_eq!(writing.judge(None, 2000), Progress::Again);
    for _ in 0..4 {
        assert_eq!(writing.judge(Some(other), 4000), Progress::Again);
    }
    assert_eq!(writing.judge(Some(other), 5000), Progress::Refused);
    assert_eq!(writing.judge(Some(card(CARD)), 6000), Progress::Written);

    let mut writing = Writing::new(&card(CARD)).expect("a reader hears it");
    assert_eq!(writing.judge(None, 10_001), Progress::Slow);
}

/// A Keri card always has its first bit, whatever a file says. Upstream never finds what it wrote.
#[test]
fn a_file_that_a_card_cannot_say_whole_is_written_as_what_it_can() {
    let mut writing = Writing::new(&card("Keri 01234567")).expect("a reader hears it");
    assert_eq!(writing.judge(Some(card("Keri 81234567")), 0), Progress::Written);
    assert!(Writing::new(&card("AWID 000000000000000000")).is_none());
}

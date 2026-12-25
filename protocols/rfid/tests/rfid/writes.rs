// SPDX-License-Identifier: GPL-3.0-only

//! The field while a blank is written, against that of Momentum for the same blocks.

use oxiflipper_golden::{Golden, pack_pulses};
use oxiflipper_rfid::t5577::{Page, PskCarrier};
use oxiflipper_rfid::{Progress, Writing, em4305, t5577};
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
fn one_block_of_the_second_page_is_written() {
    let golden = oxiflipper_golden::open("lfrfid_tools/t5577");
    let write = |page, at, is_locked| t5577::write_block(page, at, 0x89AB_CDEF, is_locked, OLD).map(field);
    assert_eq!(write(Page::Second, 3, false), Some(blocks(&golden, &["3 89ABCDEF of page 1 with 12345678"])));
    assert_ne!(write(Page::Second, 3, true), write(Page::Second, 3, false));
    assert_eq!(write(Page::Second, 4, false), None);
}

/// What no protocol uses, and a person may want for a reader that nobody knows.
#[test]
fn a_chip_can_be_set_to_all_that_it_has() {
    let golden = oxiflipper_golden::open("lfrfid_tools/settings");
    let bits = |name: &str| u32::from_str_radix(golden.cases()[0].get(name), 16).expect("it is hex");

    use t5577::{Config, Modulation, Rate};
    let block = |config| t5577::Image::new(config, &[0; 2]).expect("the chip has it").blocks()[0] & !(2 << 5);
    let plain = Config::new(Modulation::Direct, Rate::Rf8);
    for (name, modulation) in [
        ("DIRECT", Modulation::Direct),
        ("PSK1", Modulation::Psk1),
        ("PSK2", Modulation::Psk2),
        ("PSK3", Modulation::Psk3),
        ("FSK1", Modulation::Fsk1),
        ("FSK2", Modulation::Fsk2),
        ("FSK1a", Modulation::Fsk1a),
        ("FSK2a", Modulation::Fsk2a),
        ("MANCHESTER", Modulation::Manchester),
        ("BIPHASE", Modulation::Biphase),
        ("DIPHASE", Modulation::Diphase),
    ] {
        assert_eq!(block(Config { modulation, ..plain }), bits(&format!("LFRFID_T5577_MODULATION_{name}")), "{name}");
    }
    for (name, rate) in [
        ("8", Rate::Rf8),
        ("16", Rate::Rf16),
        ("32", Rate::Rf32),
        ("40", Rate::Rf40),
        ("50", Rate::Rf50),
        ("64", Rate::Rf64),
        ("100", Rate::Rf100),
        ("128", Rate::Rf128),
    ] {
        assert_eq!(block(Config { rate, ..plain }), bits(&format!("LFRFID_T5577_BITRATE_RF_{name}")), "RF/{name}");
    }
    for (name, carrier) in [("2", PskCarrier::Rf2), ("4", PskCarrier::Rf4), ("8", PskCarrier::Rf8)] {
        assert_eq!(block(Config { carrier, ..plain }), bits(&format!("LFRFID_T5577_PSKCF_RF_{name}")), "RF/{name}");
    }
    assert_eq!(block(Config { waits_for_password: true, ..plain }), bits("LFRFID_T5577_AOR"));
    assert_eq!(block(Config { has_terminator: true, ..plain }), bits("LFRFID_T5577_ST_TERMINATOR"));
    assert_eq!(block(Config { starts_late: true, ..plain }), bits("LFRFID_T5577_POR_DELAY"));
    assert!(t5577::Image::new(Config { rate: Rate::Extended(33), ..plain }, &[0; 2]).is_none());
    assert!(t5577::Image::new(plain, &[0; 8]).is_none());

    use em4305::{Config as EmConfig, Modulation as EmModulation, Rate as EmRate};
    let word = |config| {
        let image = em4305::Image::new(config, &[0; 2]).expect("the chip has it");
        image.words().find(|(at, _)| *at == 4).expect("it is the one that says it").1 & !(6 << 14)
    };
    let plain = EmConfig::new(EmModulation::Direct, EmRate::Rf8);
    let start = bits("EM4x05_SET_BITRATE(8)");
    for (name, modulation) in [
        ("NRZ", EmModulation::Direct),
        ("MANCHESTER", EmModulation::Manchester),
        ("BIPHASE", EmModulation::Biphase),
        ("MILLER", EmModulation::Miller),
        ("PSK1", EmModulation::Psk1),
        ("PSK2", EmModulation::Psk2),
        ("PSK3", EmModulation::Psk3),
        ("FSK1", EmModulation::Fsk1),
        ("FSK2", EmModulation::Fsk2),
    ] {
        let right = start | bits(&format!("EM4x05_MODULATION_{name}"));
        assert_eq!(word(EmConfig { modulation, ..plain }), right, "{name}");
    }
    for rate in [EmRate::Rf8, EmRate::Rf16, EmRate::Rf32, EmRate::Rf40, EmRate::Rf64] {
        assert_eq!(word(EmConfig { rate, ..plain }), bits(&format!("EM4x05_SET_BITRATE({})", rate as u8)), "{rate:?}");
    }
    for (name, carrier) in [("2", PskCarrier::Rf2), ("4", PskCarrier::Rf4), ("8", PskCarrier::Rf8)] {
        assert_eq!(word(EmConfig { carrier, ..plain }), start | bits(&format!("EM4x05_PSK_RF_{name}")), "RF/{name}");
    }
    for (name, config) in [
        ("READ_LOGIN_REQ", EmConfig { locks_reading: true, ..plain }),
        ("READ_HK_LOGIN_REQ", EmConfig { locks_reading_system: true, ..plain }),
        ("WRITE_LOGIN_REQ", EmConfig { locks_writing: true, ..plain }),
        ("WRITE_HK_LOGIN_REQ", EmConfig { locks_writing_system: true, ..plain }),
        ("READ_AFTER_WRITE", EmConfig { shows_what_was_written: true, ..plain }),
        ("DISABLE_ALLOWED", EmConfig { can_be_disabled: true, ..plain }),
        ("READER_TALK_FIRST", EmConfig { waits_for_reader: true, ..plain }),
        ("INVERT", EmConfig { is_inverted: true, ..plain }),
        ("PIGEON", EmConfig { is_for_pigeons: true, ..plain }),
    ] {
        assert_eq!(word(config), start | bits(&format!("EM4x05_{name}")), "{name}");
    }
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
